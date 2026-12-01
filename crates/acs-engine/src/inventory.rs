// SPDX-License-Identifier: GPL-3.0-or-later

//! Inventory: carry limits, weight and capacity, readying, dropping.
//! Spec: `docs/rules/inventory.md` (section numbers in the comments refer
//! to it). Picking up happens in `step.rs`, since it is a move.

use crate::game::{Game, Player};
use crate::magic::Spell;
use crate::step::{disappears, resolve_custom_space};
use crate::{Dir, DropRefusal, Event, Location, ReadyRefusal, Slot, SpellSource, Who};
use acs_core::model::ThingId;
use acs_core::model::{Adventure, CustomTrigger, RoomItem, ThingKind};

/// Thing 81 is Gold, counted in pieces (1.3).
pub const GOLD: ThingId = 81;
/// Most gold pieces anyone may own (1.3).
pub const GOLD_LIMIT: u16 = 25_000;
/// Most gold one pile holds: its size is two bytes (5.8), and no one owns
/// more than `GOLD_LIMIT`.
pub const PILE_LIMIT: u16 = GOLD_LIMIT;

/// How many of `thing` one individual may own (1.2-1.4).
pub fn limit(thing: ThingId) -> u16 {
    match thing {
        1..=32 => 3,
        GOLD => GOLD_LIMIT,
        _ => 1,
    }
}

/// 2.7: how many of `thing` a take of one placed with `parameter` adds
/// to an owner of `owned`: the parameter, capped at the thing's limit.
pub fn take_count(owned: u16, parameter: u8, thing: ThingId) -> u16 {
    (parameter as u16).min(limit(thing).saturating_sub(owned))
}

/// Whether a thing kind is carried (1.1).
pub fn carriable(kind: &ThingKind) -> bool {
    matches!(
        kind,
        ThingKind::Treasure { .. }
            | ThingKind::MagicItem { .. }
            | ThingKind::MissileWeapon { .. }
            | ThingKind::MeleeWeapon { .. }
            | ThingKind::Armor { .. }
            | ThingKind::MagicSpell { .. }
    )
}

/// A thing's weight, multiplier applied; 0 for things without one.
pub fn weight(adv: &Adventure, thing: ThingId) -> i32 {
    let Some(t) = adv.things.get((thing as usize).wrapping_sub(1)) else {
        return 0;
    };
    match t.kind {
        ThingKind::Treasure { carry, .. }
        | ThingKind::MagicItem { carry, .. }
        | ThingKind::MissileWeapon { carry, .. }
        | ThingKind::MeleeWeapon { carry, .. }
        | ThingKind::Armor { carry, .. } => carry.weight,
        _ => 0,
    }
}

/// 3.2: (Strength - floor((Constitution - Life Force) / 2)) x 100. The
/// wound term is halved rounding down (toward minus infinity) and not held
/// at 0, so Life Force above Constitution adds to it (21 of 20 adds 100).
pub fn capacity(strength: u8, constitution: u8, life_force: u8) -> i32 {
    let wound = (constitution as i32 - life_force as i32).div_euclid(2);
    (strength as i32 - wound) * 100
}

/// Load against capacity, for the slowdown (3.3, captured on the C64): no
/// slowdown up to half the capacity, then a straight line down to 0 at the
/// full capacity, rounding down.
pub fn slowed_speed(speed: u8, load: i32, capacity: i32) -> u8 {
    match burden(load, capacity) {
        Burden::Light => speed,
        Burden::Stopped => 0,
        Burden::Slowed => (speed as i32 * 2 * (capacity - load) / capacity) as u8,
    }
}

/// How a load sits against the capacity, as 3.3's slowdown reads it: what
/// a client shows instead of comparing the numbers itself (client 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Burden {
    /// Up to half the capacity: no slowdown.
    Light,
    /// Over half: fewer moves.
    Slowed,
    /// At the capacity or over (or no capacity): no moves.
    Stopped,
}

/// 3.3's three cases, the same tests as [`slowed_speed`].
pub fn burden(load: i32, capacity: i32) -> Burden {
    if load * 2 <= capacity {
        Burden::Light
    } else if load >= capacity || capacity <= 0 {
        Burden::Stopped
    } else {
        Burden::Slowed
    }
}

/// Creatures 2.6: Speed halved, rounding up, with an aggressive
/// individual or a player not on one's side beside one. The weight
/// slowdown comes after it.
pub fn hindered_speed(speed: u8, hindered: bool) -> u8 {
    if hindered {
        speed.div_ceil(2)
    } else {
        speed
    }
}

impl Player {
    /// Total weight carried, gold included (3.1).
    pub fn load(&self, adv: &Adventure) -> i32 {
        let items: i32 = self.possessions.iter().map(|&t| weight(adv, t)).sum();
        items + self.gold as i32 * weight(adv, GOLD)
    }

    /// (Strength - floor((Constitution - Life Force) / 2)) x 100 (3.2).
    pub fn capacity(&self) -> i32 {
        capacity(self.strength, self.constitution, self.life_force)
    }

    /// The load against the capacity (3.3).
    pub fn burden(&self, adv: &Adventure) -> Burden {
        burden(self.load(adv), self.capacity())
    }

    /// Speed after the weight slowdown: where the bar starts (3.3).
    pub fn effective_speed(&self, adv: &Adventure) -> u8 {
        self.turn_speed(adv, false)
    }

    /// A turn's full moves: Speed, halved when hindered (creatures 2.6),
    /// then the weight slowdown.
    pub fn turn_speed(&self, adv: &Adventure, hindered: bool) -> u8 {
        slowed_speed(
            hindered_speed(self.speed, hindered),
            self.load(adv),
            self.capacity(),
        )
    }
}

/// Where a drop lands.
enum Target {
    Map,
    Room {
        region: u8,
        room: u8,
        x: u8,
        y: u8,
        /// The square's top room item before the drop, if any.
        top: Option<RoomItem>,
    },
}

impl Game {
    /// Removes one `thing` from the player; clears a readied slot when the
    /// last copy goes (4.4). False if the player had none.
    pub(crate) fn take_one(&mut self, p: usize, thing: ThingId) -> bool {
        let pl = &mut self.players[p];
        if thing == GOLD {
            if pl.gold == 0 {
                return false;
            }
            pl.gold -= 1;
            return true;
        }
        let Some(i) = pl.possessions.iter().position(|&t| t == thing) else {
            return false;
        };
        pl.possessions.remove(i);
        if !pl.possessions.contains(&thing) {
            if pl.weapon == Some(thing) {
                pl.weapon = None;
            }
            if pl.armor == Some(thing) {
                pl.armor = None;
            }
        }
        true
    }

    /// The slot `thing` readies into for player `p`, or why `Ready`
    /// refuses it (section 4); the one check `ready` and the client's
    /// `Game::ready_refusal` (view.rs) share.
    pub(crate) fn ready_slot(&self, p: usize, thing: ThingId) -> Result<Slot, ReadyRefusal> {
        if thing == GOLD || !self.players[p].owns(thing) {
            return Err(ReadyRefusal::NotCarried);
        }
        match self.thing(thing).map(|t| &t.kind) {
            Some(ThingKind::MeleeWeapon { .. } | ThingKind::MissileWeapon { .. }) => Ok(Slot::Weapon),
            Some(ThingKind::Armor { .. }) => Ok(Slot::Armor),
            _ => Err(ReadyRefusal::NotWeaponOrArmor),
        }
    }

    /// `Ready { thing }` (section 4).
    pub(crate) fn ready(&mut self, thing: ThingId, ev: &mut Vec<Event>) {
        let p = self.current;
        let refuse = |reason| Event::ReadyRefused {
            player: p,
            thing,
            reason,
        };
        let slot = match self.ready_slot(p, thing) {
            Ok(slot) => slot,
            Err(reason) => {
                ev.push(refuse(reason));
                return;
            }
        };
        let pl = &mut self.players[p];
        let changed = match slot {
            Slot::Weapon => pl.weapon.replace(thing) != Some(thing),
            Slot::Armor => pl.armor.replace(thing) != Some(thing),
        };
        // 4.3, combat 6.1: a change of weapon costs a move, of armor the
        // rest of the turn. Readying what is already in hand or worn
        // changes nothing, costs nothing and reports nothing.
        if !changed {
            return;
        }
        ev.push(Event::Readied {
            player: p,
            thing,
            slot,
        });
        match slot {
            Slot::Weapon => self.spend(ev),
            Slot::Armor => self.end_turn(ev),
        }
    }

    /// Resolves the square a drop goes to (5.1, 5.3, 5.4): the own square
    /// or one of the four beside it, inside the walls, whose top is not an
    /// obstacle or a custom obstacle (portals and stores take it, on top).
    fn drop_target(&self, dir: Option<Dir>) -> Result<Target, DropRefusal> {
        let at = self.players[self.current].at;
        let Location::Room { region, room, x, y } = at else {
            return Ok(Target::Map);
        };
        let r = self.room(region, room).ok_or(DropRefusal::Wall)?;
        let (dx, dy) = dir.map(Dir::delta).unwrap_or((0, 0));
        // 5.1: the own square or one of the four beside it.
        if dx != 0 && dy != 0 {
            return Err(DropRefusal::NotBeside);
        }
        let (nx, ny) = (x as i16 + dx as i16, y as i16 + dy as i16);
        let (w, h) = (r.width as i16, r.height as i16);
        if nx <= 0 || ny <= 0 || nx >= w - 1 || ny >= h - 1 {
            return Err(DropRefusal::Wall);
        }
        let (nx, ny) = (nx as u8, ny as u8);
        let top = r.items.iter().find(|it| it.x == nx && it.y == ny).cloned();
        if let Some(it) = &top {
            let refuses = matches!(
                self.thing(it.thing).map(|t| &t.kind),
                Some(ThingKind::Obstacle { .. } | ThingKind::CustomObstacle { .. })
            );
            if refuses {
                return Err(DropRefusal::Thing { blocker: it.thing });
            }
        }
        Ok(Target::Room {
            region,
            room,
            x: nx,
            y: ny,
            top,
        })
    }

    /// A "when dropped here" custom space on top of the target that wants
    /// `thing`: casts its spell and says whether the thing is consumed (5.7).
    fn dropped_on_custom_space(
        &mut self,
        at: (u8, u8, u8, u8),
        top: &Option<RoomItem>,
        thing: ThingId,
        amount: Option<u16>,
        ev: &mut Vec<Event>,
    ) -> bool {
        let Some(it) = top else { return false };
        let Some(t) = self.thing(it.thing).cloned() else {
            return false;
        };
        let ThingKind::CustomSpace {
            placement_choice,
            trigger: CustomTrigger::WhenDroppedHere,
            action,
            destroy_needed_thing,
            ..
        } = t.kind
        else {
            return false;
        };
        let (needed, action) = resolve_custom_space(placement_choice, action, it.parameter);
        if needed != thing {
            return false;
        }
        let (region, room, x, y) = at;
        let stack = self
            .room(region, room)
            .and_then(|r| r.items.iter().position(|i| i.x == x && i.y == y));
        let depth = stack.map(|i| self.depth_of(region, room, i));
        let me = Who::Player { player: self.current };
        self.run_spell(
            Spell {
                by: me,
                target: me,
                source: SpellSource::CustomSpace,
                thing: it.thing,
                action,
                message: self.message(&t.spell_message),
                at: Location::Room { region, room, x, y },
                on: Location::Room { region, room, x, y },
                stack,
            },
            ev,
        );
        // Movement 5.9 [unknown]: one with the disappearing bit goes after
        // its spell, as one set off by a step does.
        if let (true, Some(depth)) = (disappears(&t), depth) {
            self.vanish(region, room, (x, y), it.thing, depth, ev);
        }
        if destroy_needed_thing {
            ev.push(Event::ThingUsedUp {
                player: self.current,
                thing,
                amount,
            });
        }
        destroy_needed_thing
    }

    pub(crate) fn put_on_top(&mut self, region: u8, room: u8, x: u8, y: u8, thing: ThingId, parameter: u8) {
        if let Some(r) = self
            .region_mut(region)
            .and_then(|reg| reg.rooms.get_mut(room as usize))
        {
            // The list is stored top first (movement 5.3).
            r.items.insert(
                0,
                RoomItem {
                    x,
                    y,
                    thing,
                    parameter,
                    flag: false,
                    destination: None,
                    gold: None,
                },
            );
        }
    }

    /// A pile of `amount` gold on top of a square's stack (5.8).
    pub(crate) fn put_gold(&mut self, region: u8, room: u8, x: u8, y: u8, amount: u16) {
        self.put_on_top(region, room, x, y, GOLD, 0);
        if let Some(it) = self
            .region_mut(region)
            .and_then(|reg| reg.rooms.get_mut(room as usize))
            .and_then(|r| r.items.first_mut())
        {
            it.gold = Some(amount);
        }
    }

    /// The pieces in a gold pile: its size (0 is worth 0, as on the C64),
    /// else (a pile the data gave no size) its parameter, at least 1 (2.5).
    pub(crate) fn pile_size(item: &RoomItem) -> u16 {
        item.gold.unwrap_or((item.parameter as u16).max(1))
    }

    /// Magic 3: a magic item that acts when dropped and disappears after
    /// use is used up by its drop, so it never lands (5.6).
    pub(crate) fn used_up_by_drop(&self, thing: ThingId) -> bool {
        matches!(
            self.thing(thing).map(|t| &t.kind),
            Some(ThingKind::MagicItem {
                on_drop: true,
                disappears_after_use: true,
                ..
            })
        )
    }

    /// Why player `p` can't drop `thing` anywhere (5.2), before the square
    /// is looked at: the one check `drop_thing` and the client's
    /// `Game::drop_refusal` (view.rs) share. Gold goes by `drop_gold`.
    pub(crate) fn drop_refusal_of(&self, p: usize, thing: ThingId) -> Option<DropRefusal> {
        if !self.players[p].owns(thing) {
            return Some(DropRefusal::NotCarried);
        }
        let Some(t) = self.thing(thing) else {
            return Some(DropRefusal::NotCarried);
        };
        // 5.2: spells and owner-only weapons and armor stay with the owner.
        match t.kind {
            ThingKind::MagicSpell { .. } => Some(DropRefusal::MagicSpell),
            ThingKind::MissileWeapon { stats, .. }
            | ThingKind::MeleeWeapon { stats, .. }
            | ThingKind::Armor { stats, .. }
                if !stats.usable_by_anyone =>
            {
                Some(DropRefusal::OwnerOnly)
            }
            _ => None,
        }
    }

    /// `Drop { thing, dir }` (section 5).
    pub(crate) fn drop_thing(&mut self, thing: ThingId, dir: Option<Dir>, ev: &mut Vec<Event>) {
        if thing == GOLD {
            self.drop_gold(1, dir, ev);
            return;
        }
        let p = self.current;
        let refuse = |reason| Event::DropRefused {
            player: p,
            thing,
            reason,
        };
        if let Some(reason) = self.drop_refusal_of(p, thing) {
            ev.push(refuse(reason));
            return;
        }
        let Some(t) = self.thing(thing).cloned() else {
            ev.push(refuse(DropRefusal::NotCarried));
            return;
        };
        let target = match self.drop_target(dir) {
            Ok(t) => t,
            Err(reason) => {
                ev.push(refuse(reason));
                return;
            }
        };
        let on_map = matches!(target, Target::Map);
        self.take_one(p, thing);
        let me = Who::Player { player: p };
        // Magic 2.3: it acts on the dropper unless it lands on a creature.
        let drop_spell = match t.kind {
            ThingKind::MagicItem {
                action,
                on_drop: true,
                ..
            } => {
                let (at, victim) = match &target {
                    Target::Map => (self.players[p].at, me),
                    Target::Room {
                        region, room, x, y, ..
                    } => {
                        let on = self
                            .others_in_room(*region, *room, Some(me))
                            .into_iter()
                            .find(|o| (o.x, o.y) == (*x, *y) && matches!(o.who, Who::Creature { .. }));
                        (
                            Location::Room {
                                region: *region,
                                room: *room,
                                x: *x,
                                y: *y,
                            },
                            on.map_or(me, |o| o.who),
                        )
                    }
                };
                Some(Spell {
                    by: me,
                    target: victim,
                    source: SpellSource::Dropped,
                    thing,
                    action,
                    message: self.message(&t.spell_message),
                    at,
                    on: at,
                    stack: None,
                })
            }
            _ => None,
        };
        match target {
            // 5.3: lost for good.
            Target::Map => ev.push(Event::LostOnMap { player: p, thing }),
            Target::Room {
                region,
                room,
                x,
                y,
                top,
            } => {
                if self.dropped_on_custom_space((region, room, x, y), &top, thing, None, ev) {
                    return;
                }
                if matches!(
                    t.kind,
                    ThingKind::Treasure {
                        disappears_when_dropped: true,
                        ..
                    }
                ) || self.used_up_by_drop(thing)
                {
                    ev.push(Event::VanishedWhenDropped { player: p, thing });
                } else {
                    self.put_on_top(region, room, x, y, thing, 1);
                    ev.push(Event::Dropped {
                        player: p,
                        thing,
                        at: Location::Room { region, room, x, y },
                    });
                }
            }
        }
        if let Some(s) = drop_spell {
            self.run_spell(s, ev);
        }
        if on_map {
            self.map_drop_move(ev);
        }
    }

    /// 5.9: a drop on the world map spends one move (the turn ending with
    /// the last, as any move's); a drop in a room is free.
    fn map_drop_move(&mut self, ev: &mut Vec<Event>) {
        if self.players[self.current].alive && !self.over {
            self.spend(ev);
        }
    }

    /// `DropGold { amount, dir }` (5.8).
    pub(crate) fn drop_gold(&mut self, amount: u16, dir: Option<Dir>, ev: &mut Vec<Event>) {
        let p = self.current;
        let refuse = |reason| Event::DropRefused {
            player: p,
            thing: GOLD,
            reason,
        };
        if amount == 0 || amount > PILE_LIMIT {
            ev.push(refuse(DropRefusal::BadAmount));
            return;
        }
        if self.players[p].gold < amount {
            ev.push(refuse(DropRefusal::NotCarried));
            return;
        }
        let target = match self.drop_target(dir) {
            Ok(t) => t,
            Err(reason) => {
                ev.push(refuse(reason));
                return;
            }
        };
        self.players[p].gold -= amount;
        match target {
            Target::Map => {
                ev.push(Event::GoldDropped {
                    player: p,
                    amount,
                    at: None,
                });
                self.map_drop_move(ev);
            }
            Target::Room {
                region,
                room,
                x,
                y,
                top,
            } => {
                if self.dropped_on_custom_space((region, room, x, y), &top, GOLD, Some(amount), ev) {
                    return;
                }
                let vanishes = matches!(
                    self.thing(GOLD).map(|t| &t.kind),
                    Some(ThingKind::Treasure {
                        disappears_when_dropped: true,
                        ..
                    })
                );
                if vanishes {
                    ev.push(Event::VanishedWhenDropped {
                        player: p,
                        thing: GOLD,
                    });
                } else {
                    self.put_gold(region, room, x, y, amount);
                    ev.push(Event::GoldDropped {
                        player: p,
                        amount,
                        at: Some(Location::Room { region, room, x, y }),
                    });
                }
            }
        }
    }
}
