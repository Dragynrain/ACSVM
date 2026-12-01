// SPDX-License-Identifier: GPL-3.0-or-later

//! Movement: one step on the world map or in a room, doors, terrain and the
//! things a step can run into. Spec: `docs/rules/movement.md` (section
//! numbers in the comments refer to it).

use crate::game::Game;
use crate::inventory;
use crate::magic::Spell;
use crate::{BlockReason, Dir, Event, Location, Slot, SpellSource, Who};
use acs_core::model::ThingId;
use acs_core::model::{
    Access, CustomTrigger, Destination, Passability, PlacementChoice, SpellAction, Thing, ThingKind,
};

/// Terrain numbers 12..16 (13-16 in the editor) are doors (4.4).
pub const FIRST_DOOR_TERRAIN: u8 = 12;

/// Outcome of an access check on a door or space.
enum Pass {
    Yes {
        spell: Option<SpellAction>,
        used_up: Option<ThingId>,
    },
    No(BlockReason),
}

/// Movement 5.8: a custom space's placement parameter is either the needed
/// thing or the spell's parameter. Returns the needed thing and the action.
pub(crate) fn resolve_custom_space(
    choice: PlacementChoice,
    action: SpellAction,
    placement: u8,
) -> (ThingId, SpellAction) {
    let placement = u16::from(placement);
    let (needed, parameter) = match choice {
        PlacementChoice::Thing => (placement, action.parameter),
        PlacementChoice::SpellParameter => (action.parameter, placement),
    };
    (
        needed,
        SpellAction {
            kind: action.kind,
            parameter,
        },
    )
}

/// Movement 5.9: bit 4 of the first property byte makes a space, custom
/// space, obstacle or custom obstacle go once it is set off. A portal with
/// it goes only once a player has passed (the portal step), not under
/// Activate All (engine choice; carriable things use the bit otherwise).
pub(crate) fn disappears(t: &Thing) -> bool {
    matches!(
        t.kind,
        ThingKind::Space { .. }
            | ThingKind::CustomSpace { .. }
            | ThingKind::Obstacle { .. }
            | ThingKind::CustomObstacle { .. }
    ) && t.raw[0] & 0x10 != 0
}

/// Movement 5.5: a custom obstacle's bump runs its spell only with bit 6
/// of the second property byte.
pub(crate) fn bump_runs_spell(t: &Thing) -> bool {
    t.raw[1] & 0x40 != 0
}

/// Movement 5.5, 5.8: a custom obstacle's action with its parameter: the
/// placement's when bit 7 of the first property byte is set, else the
/// master's (its fourth property byte).
pub(crate) fn custom_obstacle_action(t: &Thing, action: SpellAction, placement: u8) -> SpellAction {
    SpellAction {
        kind: action.kind,
        parameter: if t.raw[0] & 0x80 != 0 {
            placement.into()
        } else {
            action.parameter
        },
    }
}

impl Game {
    /// How many things lie below room item `index` on its square: its
    /// depth from the bottom of the stack, which things put on top (magic
    /// 3.13) and things taken from above it leave alone.
    pub(crate) fn depth_of(&self, region: u8, room: u8, index: usize) -> usize {
        let Some(r) = self.room(region, room) else {
            return 0;
        };
        let Some(it) = r.items.get(index) else {
            return 0;
        };
        r.items
            .iter()
            .skip(index + 1)
            .filter(|o| (o.x, o.y) == (it.x, it.y))
            .count()
    }

    /// Movement 5.9: a thing that disappears leaves the square as a take
    /// does: the highest `thing` on (x, y) at most `depth` from the bottom
    /// (the one set off, wherever spells since have moved it).
    pub(crate) fn vanish(
        &mut self,
        region: u8,
        room: u8,
        (x, y): (u8, u8),
        thing: ThingId,
        depth: usize,
        ev: &mut Vec<Event>,
    ) {
        let Some(r) = self.room(region, room) else {
            return;
        };
        let square: Vec<usize> = r
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| (it.x, it.y) == (x, y))
            .map(|(i, _)| i)
            .collect();
        let n = square.len();
        let found = square
            .iter()
            .enumerate()
            .skip(n.saturating_sub(depth + 1))
            .find(|(_, &i)| r.items[i].thing == thing)
            .map(|(_, &i)| i);
        if let Some(i) = found {
            self.remove_item(region, room, i);
            let at = Location::Room { region, room, x, y };
            ev.push(Event::ObstacleVanished { at, thing });
        }
    }

    /// Inventory 3.5: a player's take ends the turn when 4 x the thing's
    /// weight is more than its capacity (3.2, wounds included); exactly a
    /// quarter or less does not.
    fn heavy_take(&self, p: usize, weight: i32) -> bool {
        4 * weight > self.players[p].capacity()
    }

    /// A take's cost (inventory 2.1, 3.5): its one step, or, when heavy,
    /// the rest of the turn.
    fn spend_take(&mut self, heavy: bool, ev: &mut Vec<Event>) {
        if heavy {
            self.players[self.current].moves_left = 0;
            self.end_turn(ev);
        } else {
            self.spend(ev);
        }
    }

    pub(crate) fn step(&mut self, dir: Dir, ev: &mut Vec<Event>) {
        let p = self.current;
        let from = self.players[p].at;
        if dir.is_diagonal() && !self.rules.diagonals {
            ev.push(Event::Blocked {
                player: p,
                target: from,
                reason: BlockReason::Diagonal,
                message: None,
            });
            return;
        }
        if self.players[p].moves_left == 0 {
            ev.push(Event::Blocked {
                player: p,
                target: from,
                reason: BlockReason::NoMovesLeft,
                message: None,
            });
            return;
        }
        // Creatures 2.2: every room the player is in this turn counts (also
        // after a `place`, which records nothing itself).
        if let Some(r) = from.room() {
            if !self.turn_rooms.contains(&r) {
                self.turn_rooms.push(r);
            }
        }
        match from {
            Location::World { x, y } => self.step_on_map(p, x, y, dir, ev),
            Location::Room { region, room, x, y } => self.step_in_room(p, region, room, x, y, dir, ev),
        }
    }

    // ---- world map (section 4) -------------------------------------------

    pub(crate) fn tile(&self, x: u8, y: u8) -> u8 {
        self.adv
            .world
            .tiles
            .get(y as usize)
            .and_then(|row| row.get(x as usize))
            .copied()
            .unwrap_or(0)
    }

    /// World map width and height, taken from the map itself: 40 x 40 in
    /// Classic (4.1), up to `limits.world_size` in Extended.
    fn map_size(&self) -> (i16, i16) {
        let tiles = &self.adv.world.tiles;
        let w = tiles.first().map_or(0, Vec::len);
        (w as i16, tiles.len() as i16)
    }

    pub(crate) fn on_map(&self, x: u8, y: u8) -> bool {
        let (w, h) = self.map_size();
        (x as i16) < w && (y as i16) < h
    }

    fn map_target(&self, x: u8, y: u8, dir: Dir) -> Option<(u8, u8)> {
        let (dx, dy) = dir.delta();
        let (nx, ny) = (x as i16 + dx as i16, y as i16 + dy as i16);
        let (w, h) = self.map_size();
        if w == 0 || h == 0 {
            None
        } else if self.adv.world.wraps {
            Some((nx.rem_euclid(w) as u8, ny.rem_euclid(h) as u8))
        } else if (0..w).contains(&nx) && (0..h).contains(&ny) {
            Some((nx as u8, ny as u8))
        } else {
            None
        }
    }

    /// A door into another room (movement 2.3, creatures 2.2.4): the
    /// door's step is taken, the turn ends, and the moves left (if any)
    /// start the player's next turn, not halved, however long it waits for
    /// its region's visit.
    pub(crate) fn carry_through_door(&mut self, p: usize, ev: &mut Vec<Event>) {
        let left = self.players[p].moves_left.saturating_sub(1);
        self.players[p].moves_left = 0;
        self.carried.retain(|&(q, _)| q != p);
        if left > 0 {
            self.carried.push((p, left));
        }
        self.end_turn(ev);
    }

    fn step_on_map(&mut self, p: usize, x: u8, y: u8, dir: Dir, ev: &mut Vec<Event>) {
        let from = Location::World { x, y };
        let Some((nx, ny)) = self.map_target(x, y, dir) else {
            ev.push(Event::Blocked {
                player: p,
                target: from,
                reason: BlockReason::MapEdge,
                message: None,
            });
            return;
        };
        let to = Location::World { x: nx, y: ny };
        let t = self.tile(nx, ny);

        if t >= FIRST_DOOR_TERRAIN {
            let door = self
                .adv
                .world
                .doors
                .iter()
                .find(|d| d.at.x == nx && d.at.y == ny)
                .map(|d| d.destination);
            if let Some(dest) = door {
                self.travel(p, from, Some(dest), None, ev);
                if !self.players[p].alive {
                    return;
                }
                // 2.3, creatures 2.2.4: a map door into a room ends the
                // turn; the moves left go to the next turn's start.
                if self.players[p].at.room().is_some_and(|(rg, _)| rg != 0) {
                    self.carry_through_door(p, ev);
                } else {
                    self.spend(ev);
                }
                return;
            }
        }

        let Some(terrain) = self.adv.world.terrain.get(t as usize).cloned() else {
            self.map_move(p, from, to, ev);
            return;
        };
        match terrain.passability {
            Passability::Impassable => ev.push(Event::Blocked {
                player: p,
                target: to,
                reason: BlockReason::Terrain { terrain: t },
                message: None,
            }),
            Passability::Open => self.map_move(p, from, to, ev),
            Passability::OwnersOf => {
                if self.players[p].owns(terrain.parameter) {
                    self.map_move(p, from, to, ev);
                } else {
                    ev.push(Event::Blocked {
                        player: p,
                        target: to,
                        reason: BlockReason::NeedsThing {
                            thing: terrain.parameter,
                        },
                        message: None,
                    });
                }
            }
            Passability::TriggersSpell => {
                // 4.3: the spell runs once the character is there.
                self.players[p].at = to;
                ev.push(Event::Moved { player: p, from, to });
                if let Some((action, message)) = self.thing_spell(terrain.parameter) {
                    let me = Who::Player { player: p };
                    self.run_spell(
                        Spell {
                            by: me,
                            target: me,
                            source: SpellSource::Terrain,
                            thing: terrain.parameter,
                            action,
                            message,
                            at: to,
                            on: to,
                            stack: None,
                        },
                        ev,
                    );
                    if !self.players[p].alive {
                        return;
                    }
                }
                self.map_step_done(p, to, ev);
            }
        }
    }

    /// A completed step onto an open map square.
    fn map_move(&mut self, p: usize, from: Location, to: Location, ev: &mut Vec<Event>) {
        self.players[p].at = to;
        ev.push(Event::Moved { player: p, from, to });
        self.map_step_done(p, to, ev);
    }

    /// Encounters 2.1: the move is used, then (if the player still stands
    /// on the square it stepped onto) the encounter check; entering an
    /// area ends the turn (5.1).
    fn map_step_done(&mut self, p: usize, to: Location, ev: &mut Vec<Event>) {
        let pl = &mut self.players[p];
        pl.moves_left = pl.moves_left.saturating_sub(1);
        let entered = match to {
            Location::World { x, y } if self.players[p].at == to => self.after_map_step(p, x, y, ev),
            _ => false,
        };
        if entered || self.players[p].moves_left == 0 {
            self.end_turn(ev);
        }
    }

    /// The spell a carried thing (magic spell or magic item) holds.
    fn thing_spell(&self, thing: ThingId) -> Option<(SpellAction, Option<String>)> {
        let t = self.thing(thing)?;
        let action = match t.kind {
            ThingKind::MagicSpell { action, .. } | ThingKind::MagicItem { action, .. } => action,
            _ => return None,
        };
        Some((action, self.message(&t.spell_message)))
    }

    /// Combat 2.7: player `p` moves into `target`. Holding a melee weapon
    /// it attacks; owning one, it readies its lowest-numbered (a move if
    /// the weapon in hand changes) and attacks; owning none, nothing
    /// happens and no move is used. The attack ends the turn (2.5).
    fn player_attack(&mut self, p: usize, target: Who, ev: &mut Vec<Event>) {
        let me = Who::Player { player: p };
        if self.held_melee(me).is_none() {
            let Some(t) = self.owned_melee(me) else {
                ev.push(match target {
                    Who::Creature { region, slot } => Event::BumpedCreature {
                        player: p,
                        region,
                        room: self.creature(region, slot).map_or(0, |c| c.room),
                        resident: slot,
                    },
                    Who::Player { player } => Event::BumpedPlayer {
                        player: p,
                        other: player,
                    },
                });
                return;
            };
            if self.set_weapon(me, t) {
                ev.push(Event::Readied {
                    player: p,
                    thing: t,
                    slot: Slot::Weapon,
                });
                let pl = &mut self.players[p];
                pl.moves_left = pl.moves_left.saturating_sub(1);
            }
        }
        let (left, full) = (self.players[p].moves_left, self.players[p].turn_moves);
        self.attack(me, target, left, full, ev);
        self.players[p].moves_left = 0;
        if self.players[p].alive && !self.over {
            self.end_turn(ev);
        }
    }

    // ---- rooms (section 5) -----------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn step_in_room(&mut self, p: usize, region: u8, room: u8, x: u8, y: u8, dir: Dir, ev: &mut Vec<Event>) {
        let from = Location::Room { region, room, x, y };
        let Some(r) = self.room(region, room) else {
            // Standing in a room that is gone: only a tool can do that.
            self.send_to_start(p, from, ev);
            return;
        };
        let (w, h) = (r.width as i16, r.height as i16);
        let (dx, dy) = dir.delta();
        let (nx, ny) = (x as i16 + dx as i16, y as i16 + dy as i16);
        if !(0..w).contains(&nx) || !(0..h).contains(&ny) {
            ev.push(Event::Blocked {
                player: p,
                target: from,
                reason: BlockReason::Wall,
                message: None,
            });
            return;
        }
        let (nx, ny) = (nx as u8, ny as u8);
        let to = Location::Room {
            region,
            room,
            x: nx,
            y: ny,
        };
        let edge = nx == 0 || ny == 0 || nx as i16 == w - 1 || ny as i16 == h - 1;
        // Encounters 7.1, 3.5: an area's door leads where its entry in the
        // area door table says; into a room of a region it ends the turn as
        // a room door into another room does (2.3).
        if let Some(n) = self.area_door(to) {
            self.leave_area(p, room, n, ev);
            if !self.players[p].alive || self.over {
                return;
            }
            if self.players[p].at.room().is_some() {
                self.carry_through_door(p, ev);
            } else {
                self.spend(ev);
            }
            return;
        }

        // 5.4: residents stand above everything.
        let resident = self.region(region).and_then(|reg| {
            reg.residents
                .iter()
                .position(|c| c.in_use && c.room == room && c.x == nx && c.y == ny)
        });
        // Combat 2.7: moving into any individual is an attack.
        let other = self
            .players
            .iter()
            .enumerate()
            .position(|(i, o)| i != p && o.alive && o.at == to);
        let target = match (resident, other) {
            (Some(slot), _) => Some(Who::Creature { region, slot }),
            (None, Some(other)) => Some(Who::Player { player: other }),
            _ => None,
        };
        if let Some(target) = target {
            self.player_attack(p, target, ev);
            return;
        }

        // 5.3: only the top of the stack decides.
        let top = r.items.iter().position(|it| it.x == nx && it.y == ny);
        let Some(index) = top else {
            if edge {
                ev.push(Event::Blocked {
                    player: p,
                    target: to,
                    reason: BlockReason::Wall,
                    message: None,
                });
            } else {
                self.move_to(p, from, to, ev);
            }
            return;
        };
        let item = r.items[index].clone();
        let Some(thing) = self.thing(item.thing).cloned() else {
            self.move_to(p, from, to, ev);
            return;
        };
        // 5.9: the thing set off, should it disappear.
        let depth = self.depth_of(region, room, index);
        let goes = disappears(&thing);
        let blocked_message = self.message(&thing.blocked_message);
        let spell_message = self.message(&thing.spell_message);
        let block = |reason| Event::Blocked {
            player: p,
            target: to,
            reason,
            message: blocked_message.clone(),
        };
        let me = Who::Player { player: p };
        // Magic 2.1: the spell acts on the one who set it off, at this
        // square; a summons or an Add to Room (3.2, 3.13) takes effect on
        // the setting-off thing's square: the space, the obstacle, the
        // portal in this room, the item; for an obstacle or portal on the
        // wall line, the bumper's own square.
        let on = if edge { from } else { to };
        let spell = |source, action, stack| Spell {
            by: me,
            target: me,
            source,
            thing: item.thing,
            action,
            message: spell_message.clone(),
            at: to,
            on: match source {
                SpellSource::Obstacle | SpellSource::CustomObstacle | SpellSource::Portal => on,
                _ => to,
            },
            stack,
        };

        match thing.kind {
            // 5.10 / inventory 2.1: take it; the character stays on its own
            // square (captured on the C64) and the take spends one step.
            ThingKind::Treasure { .. }
            | ThingKind::MagicItem { .. }
            | ThingKind::MissileWeapon { .. }
            | ThingKind::MeleeWeapon { .. }
            | ThingKind::Armor { .. }
            | ThingKind::MagicSpell { .. } => {
                // Inventory 2.2: at the limit the move is refused.
                let limit = inventory::limit(item.thing);
                if self.players[p].count(item.thing) >= limit {
                    ev.push(block(BlockReason::CarryLimit { thing: item.thing }));
                    return;
                }
                if item.thing == inventory::GOLD {
                    // Inventory 2.5: the pile's size (its amount record).
                    let pile = Game::pile_size(&item);
                    let amount = pile.min(limit - self.players[p].gold);
                    self.players[p].gold += amount;
                    if amount < pile {
                        self.set_pile(region, room, index, pile - amount);
                    } else {
                        self.remove_item(region, room, index);
                    }
                    ev.push(Event::GoldPickedUp { player: p, amount });
                    // Inventory 3.5: the pile weighs its pieces x Gold's.
                    let heavy =
                        self.heavy_take(p, pile as i32 * inventory::weight(&self.adv, inventory::GOLD));
                    self.spend_take(heavy, ev);
                    return;
                }
                // Inventory 3.5: judged on the capacity at the take.
                let heavy = self.heavy_take(p, inventory::weight(&self.adv, item.thing));
                self.remove_item(region, room, index);
                // Inventory 2.7: the take adds the placed parameter, capped
                // at the limit; a 0 is taken off the floor but owns nothing.
                let n = inventory::take_count(self.players[p].count(item.thing), item.parameter, item.thing);
                for _ in 0..n {
                    self.players[p].possessions.push(item.thing);
                }
                ev.push(Event::PickedUp {
                    player: p,
                    thing: item.thing,
                });
                // Inventory 2.4: picking up a weapon readies it (not one
                // taken with nothing owned, 2.7).
                if n > 0
                    && matches!(
                        thing.kind,
                        ThingKind::MeleeWeapon { .. } | ThingKind::MissileWeapon { .. }
                    )
                {
                    self.players[p].weapon = Some(item.thing);
                    ev.push(Event::Readied {
                        player: p,
                        thing: item.thing,
                        slot: Slot::Weapon,
                    });
                }
                if let ThingKind::MagicItem {
                    action,
                    on_pickup: true,
                    ..
                } = thing.kind
                {
                    // Magic 2.2: it acts on the one who picked it up.
                    self.run_spell(spell(SpellSource::PickedUp, action, None), ev);
                    if !self.players[p].alive {
                        return;
                    }
                }
                self.spend_take(heavy, ev);
            }
            // Section 6.
            ThingKind::Portal {
                access,
                destroy_needed_thing,
                ..
            } => match self.check_access(p, &access, destroy_needed_thing) {
                Pass::No(reason) => ev.push(block(reason)),
                Pass::Yes { spell: s, used_up } => {
                    if let Some(a) = s {
                        self.run_spell(spell(SpellSource::Portal, a, Some(index)), ev);
                        if !self.players[p].alive {
                            return;
                        }
                    }
                    self.use_up(p, used_up, ev);
                    // 5.9 [unknown]: one with the bit goes once it has let
                    // the player through (not under Activate All).
                    if thing.raw[0] & 0x10 != 0 {
                        self.vanish(region, room, (nx, ny), item.thing, depth, ev);
                    }
                    // Read by nothing; kept for the state fingerprint
                    // (`Game::turn_exits`).
                    self.turn_exits.push((region, room, nx, ny));
                    self.travel(p, from, item.destination, Some(item.thing), ev);
                    // 2.3, creatures 2.2.4: a room door into another room
                    // (of this region or another) ends the turn; the moves
                    // left go to the next turn's start.
                    let at = self.players[p].at;
                    if at.room().is_some() && at.room() != from.room() {
                        self.carry_through_door(p, ev);
                    } else {
                        self.spend(ev);
                    }
                }
            },
            ThingKind::Space { access, .. } => match self.check_access(p, &access, false) {
                Pass::No(reason) => ev.push(block(reason)),
                Pass::Yes { spell: s, .. } => {
                    self.players[p].at = to;
                    ev.push(Event::Moved { player: p, from, to });
                    if let Some(a) = s {
                        self.run_spell(spell(SpellSource::Space, a, Some(index)), ev);
                    }
                    // 5.9: after its spell, the space goes.
                    if goes {
                        self.vanish(region, room, (nx, ny), item.thing, depth, ev);
                    }
                    if !self.players[p].alive {
                        return;
                    }
                    self.spend(ev);
                }
            },
            // 5.8: the placement parameter is either the needed thing or
            // the spell's parameter.
            ThingKind::CustomSpace {
                placement_choice,
                trigger,
                action,
                destroy_needed_thing,
                ..
            } => {
                let (needed, action) = resolve_custom_space(placement_choice, action, item.parameter);
                let owns = self.players[p].owns(needed);
                let (passes, fires, used_up) = match trigger {
                    CustomTrigger::WhenMovedOnto => (true, true, None),
                    CustomTrigger::WhenDroppedHere => (true, false, None),
                    CustomTrigger::OpenToOwnersOf => {
                        (owns, owns, (owns && destroy_needed_thing).then_some(needed))
                    }
                    CustomTrigger::OpenToNonOwnersOf => (!owns, !owns, None),
                };
                if !passes {
                    let reason = if owns {
                        BlockReason::ClosedToOwnersOf { thing: needed }
                    } else {
                        BlockReason::NeedsThing { thing: needed }
                    };
                    ev.push(block(reason));
                    return;
                }
                self.players[p].at = to;
                ev.push(Event::Moved { player: p, from, to });
                if fires {
                    self.run_spell(spell(SpellSource::CustomSpace, action, Some(index)), ev);
                    if !self.players[p].alive {
                        return;
                    }
                }
                self.use_up(p, used_up, ev);
                // 5.9: one set off goes after its spell ("when dropped
                // here" is not set off by a step).
                if goes && fires {
                    self.vanish(region, room, (nx, ny), item.thing, depth, ev);
                }
                self.spend(ev);
            }
            ThingKind::Obstacle {
                bump_invokes_spell,
                action,
                ..
            } => {
                ev.push(block(BlockReason::Obstacle { thing: item.thing }));
                if bump_invokes_spell {
                    self.run_spell(spell(SpellSource::Obstacle, action, Some(index)), ev);
                }
                // 5.9: bit 4 of the first property byte = vanishes when bumped.
                if goes {
                    self.vanish(region, room, (nx, ny), item.thing, depth, ev);
                }
            }
            // 5.5: the spell only with its bump bit, the parameter by the
            // placement choice; 5.9: it goes, the spell run or not.
            ThingKind::CustomObstacle { action, .. } => {
                ev.push(block(BlockReason::Obstacle { thing: item.thing }));
                if bump_runs_spell(&thing) {
                    let action = custom_obstacle_action(&thing, action, item.parameter);
                    self.run_spell(spell(SpellSource::CustomObstacle, action, Some(index)), ev);
                }
                if goes {
                    self.vanish(region, room, (nx, ny), item.thing, depth, ev);
                }
            }
            // Stores 3.2: an ordinary step onto the store's square (one
            // move, ending no turn: 3.7), and the store opens there.
            ThingKind::Store { .. } => {
                self.players[p].at = to;
                ev.push(Event::Moved { player: p, from, to });
                let pl = &mut self.players[p];
                pl.moves_left = pl.moves_left.saturating_sub(1);
                self.open_store(p, region, ev);
            }
            ThingKind::RoomFloor { .. } | ThingKind::Undefined | ThingKind::Unknown { .. } => {
                if edge {
                    ev.push(block(BlockReason::Wall));
                } else {
                    self.move_to(p, from, to, ev);
                }
            }
        }
    }

    fn check_access(&self, p: usize, access: &Access, destroy: bool) -> Pass {
        let player = &self.players[p];
        match *access {
            Access::Anyone => Pass::Yes {
                spell: None,
                used_up: None,
            },
            Access::InvokeSpell { action } => Pass::Yes {
                spell: Some(action),
                used_up: None,
            },
            Access::OwnersOf { thing } => {
                if player.owns(thing) {
                    Pass::Yes {
                        spell: None,
                        used_up: destroy.then_some(thing),
                    }
                } else {
                    Pass::No(BlockReason::NeedsThing { thing })
                }
            }
            Access::NonOwnersOf { thing } => {
                if player.owns(thing) {
                    Pass::No(BlockReason::ClosedToOwnersOf { thing })
                } else {
                    Pass::Yes {
                        spell: None,
                        used_up: None,
                    }
                }
            }
        }
    }

    fn use_up(&mut self, p: usize, thing: Option<ThingId>, ev: &mut Vec<Event>) {
        let Some(thing) = thing else { return };
        if self.take_one(p, thing) {
            ev.push(Event::ThingUsedUp {
                player: p,
                thing,
                amount: None,
            });
        }
    }

    /// What is left of a gold pile.
    pub(crate) fn set_pile(&mut self, region: u8, room: u8, index: usize, amount: u16) {
        if let Some(it) = self
            .region_mut(region)
            .and_then(|reg| reg.rooms.get_mut(room as usize))
            .and_then(|r| r.items.get_mut(index))
        {
            it.gold = Some(amount);
        }
    }

    pub(crate) fn remove_item(&mut self, region: u8, room: u8, index: usize) {
        if let Some(r) = self
            .region_mut(region)
            .and_then(|reg| reg.rooms.get_mut(room as usize))
        {
            if index < r.items.len() {
                r.items.remove(index);
            }
        }
    }

    // ---- shared ------------------------------------------------------------

    /// An ordinary step onto `to`.
    fn move_to(&mut self, p: usize, from: Location, to: Location, ev: &mut Vec<Event>) {
        self.players[p].at = to;
        ev.push(Event::Moved { player: p, from, to });
        self.spend(ev);
    }

    /// Goes through a door to `dest` (6.2-6.5). Does not spend the step.
    fn travel(
        &mut self,
        p: usize,
        from: Location,
        dest: Option<Destination>,
        thing: Option<ThingId>,
        ev: &mut Vec<Event>,
    ) {
        let to = match dest {
            Some(Destination::WorldMap { x, y }) if self.on_map(x, y) => Some(Location::World { x, y }),
            Some(Destination::Room { region, room, x, y }) => self
                .room(region, room)
                .filter(|r| x < r.width && y < r.height)
                .map(|_| Location::Room { region, room, x, y }),
            _ => None,
        };
        let Some(to) = to else {
            // 6.5: a door no editor can build (a missing region, a room
            // slot past the region's rooms, a square outside the room or
            // the map, or no destination at all) goes as a deleted room
            // does (6.4), with a diagnostic first.
            let deleted = matches!(dest, Some(Destination::Room { region, room, .. })
                if self.region(region)
                    .and_then(|r| r.rooms.get(room as usize))
                    .is_some_and(|r| r.deleted));
            if !deleted {
                ev.push(Event::DoorLeadsNowhere { player: p, dest });
            }
            self.send_to_start(p, from, ev);
            return;
        };
        // 6.3 / creatures 5.4: the arrival lands on the destination even
        // when someone stands there (capture.md 10.10.5).
        self.players[p].at = to;
        ev.push(Event::TookDoor {
            player: p,
            from,
            to,
            thing,
        });
        self.arrive(p, from, to, ev);
    }

    /// 6.4: a door into a deleted room puts players at the start.
    fn send_to_start(&mut self, p: usize, from: Location, ev: &mut Vec<Event>) {
        let s = self.adv.world.start;
        let to = Location::World { x: s.x, y: s.y };
        self.players[p].at = to;
        ev.push(Event::SentToStart { player: p });
        self.arrive(p, from, to, ev);
    }

    /// Region and room changes after a jump, and the room's encounter roll.
    pub(crate) fn arrive(&mut self, p: usize, from: Location, to: Location, ev: &mut Vec<Event>) {
        // Encounters 7.2: an area left any way (a portal among its items,
        // a door into a deleted room) closes once no living player is in
        // it, as through its exit door.
        if let Some((0, area)) = from.room() {
            if to.room() != from.room() {
                self.close_if_empty(area, ev);
            }
        }
        let (old, new) = (from.region(), to.region());
        if old != new {
            if old != 0 {
                ev.push(Event::LeftRegion {
                    player: p,
                    region: old,
                });
            }
            if new != 0 {
                ev.push(Event::EnteredRegion {
                    player: p,
                    region: new,
                });
            } else {
                ev.push(Event::EnteredWorldMap { player: p });
            }
        }
        if let Some((region, room)) = to.room() {
            if from.room() != Some((region, room)) {
                if !self.turn_rooms.contains(&(region, room)) {
                    self.turn_rooms.push((region, room));
                }
                ev.push(Event::EnteredRoom {
                    player: p,
                    region,
                    room,
                });
                self.roll_room_encounter(p, region, room, ev);
            }
        }
    }

    /// 7.2: one roll on entering a room.
    fn roll_room_encounter(&mut self, p: usize, region: u8, room: u8, ev: &mut Vec<Event>) {
        let Some(reg) = self.region(region) else {
            return;
        };
        let Some(r) = reg.rooms.get(room as usize) else {
            return;
        };
        let slot = r.random_creature;
        let chance = r.random_chance;
        let usable = reg.random_creatures.get(slot as usize).is_some_and(|c| c.in_use);
        // The region's slots are its creature limit (16 in Classic). The
        // room cap only binds in Extended, where regions hold more.
        let limits = &self.adv.limits;
        let present = reg.residents.iter().filter(|c| c.in_use).count();
        let in_room = reg
            .residents
            .iter()
            .filter(|c| c.in_use && c.room == room)
            .count();
        let slots = reg.residents.len().min(limits.residents_per_region as usize);
        let full = present >= slots || in_room >= limits.creatures_per_room as usize;
        if chance == 0 || !usable || full {
            return;
        }
        if self.rng.percent(chance) {
            // Creatures 3.2, 3.3: an empty square and the lowest free slot.
            let placed = self.place_random(region, room, slot);
            ev.push(Event::RoomEncounter {
                player: p,
                region,
                room,
                creature: slot,
                slot: placed.map(|(s, _)| s),
                at: placed.map(|(_, at)| at),
            });
        }
    }
}
