// SPDX-License-Identifier: GPL-3.0-or-later

//! One creature's turn: casting, the overburdened drop, readying, choosing
//! a goal, firing at it or walking towards it, and stepping into an
//! individual to attack it. Spec: `docs/rules/creatures.md` sections 5-8,
//! `docs/rules/magic.md` section 6 and `docs/rules/combat.md` sections 2,
//! 6.2 and 8.1.

use crate::combat::{self, strike_cost};
use crate::creatures::{self, is_fighter, is_foe, Other};
use crate::game::{CarriedMoves, Game};
use crate::inventory::{self, GOLD, GOLD_LIMIT};
use crate::magic::{self, add_possession, take_possession, Spell};
use crate::step;
use crate::{Dir, Event, Location, RemovalReason, SpellSource, Who};
use acs_core::model::{Access, Alignment, Creature, Destination, SpellAction, SpellActionKind, ThingKind};

use acs_core::model::ThingId;
use Alignment::{Enemy, Friend, Neutral, Thief};

/// A rank that never makes a goal (6.3, 6.4).
const NONE: u16 = u16::MAX;
/// A best score at or above this is no goal (6.2).
const NO_GOAL: u16 = 200;

/// 6.3: the rank of individual `o` for creature `c` (lower is more wanted).
fn rank_individual(c: &Creature, o: &Other) -> u16 {
    let fighter = is_fighter(c);
    // Columns: player, A friend, P friend, A enemy, P enemy, A neutral,
    // P neutral, A thief, P thief.
    let col = match o.alignment {
        None => 0,
        Some(a) => {
            let base = match a {
                Friend => 1,
                Enemy => 3,
                Neutral => 5,
                Thief => 7,
            };
            base + usize::from(!o.aggressive)
        }
    };
    const N: u16 = NONE;
    let row: [u16; 9] = match (c.strategy.alignment, fighter) {
        (Enemy, true) => [0, 4, 6, N, N, 80, 84, 80, 84],
        (Friend, true) => [32, N, N, 0, 4, 3, N, 5, N],
        (Neutral, true) => [1, 0, 4, 0, 4, 6, 8, 2, 6],
        (Enemy, false) => [N, N, N, 29, 25, N, N, N, N],
        (Friend, false) => [26, N, N, N, N, N, N, N, N],
        (Thief, _) | (Neutral, false) => [N; 9],
    };
    row[col]
}

/// 6.4: the ranks of an exit, gold and other treasure for creature `c`.
fn rank_things(c: &Creature) -> (u16, u16, u16) {
    match (c.strategy.alignment, is_fighter(c)) {
        (Enemy, true) => (96, 128, NONE),
        (Neutral, true) => (96, 96, NONE),
        (Friend, true) => (96, NONE, NONE),
        (Thief, _) => (96, 32, 32),
        (Enemy, false) => (32, 96, NONE),
        (Friend, false) | (Neutral, false) => (32, NONE, NONE),
    }
}

fn steps(a: (u8, u8), b: (u8, u8)) -> u16 {
    (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as u16
}

/// What a square is to a creature (5.1-5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sq {
    Open,
    /// Gold or a treasure it picks up (room item index).
    Take(usize),
    /// A door it may take (room item index).
    Door(usize),
    /// An individual a fighter would strike, at this step cost (combat
    /// 2.2).
    Strike(Who, u16),
    /// 5.1 (engine choice): the goal individual's square, its top thing an
    /// obstacle or custom obstacle (room item index), for a creature that
    /// does not strike: picking it bumps the obstacle.
    Bump(usize),
    Closed,
}

/// A turn's goal (6.2): its square, and the individual when it is one.
#[derive(Debug, Clone, Copy)]
struct Goal {
    at: (u8, u8),
    individual: Option<Other>,
}

/// What a step choice came to (6.5, 2.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stepped {
    /// It moved and may go on.
    Moved,
    /// It stood: nowhere open, or (2.7.3) a step onto an ordinary square
    /// cancelled for want of a move.
    Stood,
    /// An action that ends the turn: an attack, a door, a pick-up, a gift.
    Ended,
}

/// What a creature's magic came to at its turn's top (magic 6.3, 6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Magic {
    None,
    /// It cast a spell: the turn is over.
    Cast,
    /// It used a magic item: two moves, the turn goes on.
    Used,
}

/// Magic 6.4: whether a creature casts `action` at its goal, a foe or a
/// friend: hurtful spells at foes, helpful ones at friends, a summons (a
/// creature number) at either.
fn fits(action: SpellAction, foe: bool) -> bool {
    if action.kind == SpellActionKind::SummonOrBanish && action.parameter != 0 {
        return true;
    }
    magic::hurtful(action) == Some(foe)
}

/// The 4 squares beside, in the order a step looks at them (6.5).
const STEP_DIRS: [Dir; 4] = [Dir::S, Dir::N, Dir::E, Dir::W];

impl Game {
    /// One creature's turn (2.5, 2.7, 8.1, 8.2, 6.6), with drift and the
    /// healing die at its top and a healing roll for each move it leaves
    /// unused (magic 5.1, 5.3, 5.4).
    pub(crate) fn creature_turn(&mut self, region: u8, slot: usize, ev: &mut Vec<Event>) {
        let me = Who::Creature { region, slot };
        if let Some((left, full)) = self.creature_acts(region, slot, ev) {
            self.idle_moves(me, left, full, ev);
        }
    }

    /// The turn itself; the moves left unused and the turn's full moves,
    /// unless it cast or used an item (or died). Creatures 2.7: a loop of
    /// actions, the test for moves left after each, so the first action
    /// is always taken, even with no move (Speed 0).
    fn creature_acts(&mut self, region: u8, slot: usize, ev: &mut Vec<Event>) -> Option<(u8, u8)> {
        let me = Who::Creature { region, slot };
        // Inventory 3.4, creatures 2.5: catch-up and drift, then the moves
        // from the Life Force before the die, then the healing die.
        self.turn_drift(me);
        let c = self.creature(region, slot)?.clone();
        // Creatures 2.6: halved, rounding up, with a foe beside it. 5.4: a
        // turn after a door starts with the moves carried through it, not
        // halved and not cut by the load, its full moves (for the idle
        // healing roll, magic 5.3.1) those of the door turn; with none
        // carried, the full bar.
        let hindered = self.threatened(&c, me);
        let carried = self
            .creature_carried
            .iter()
            .position(|m| (m.region, m.slot) == (region, slot))
            .map(|i| self.creature_carried.remove(i));
        let (moves, full) = match carried {
            Some(m) => (m.moves, m.full),
            None => {
                let m = creatures::turn_speed(&self.adv, &c, hindered);
                (m, m)
            }
        };
        self.turn_die(me, ev);
        ev.push(Event::CreatureTurn { region, slot, moves });
        let mut left = moves;
        // 4.5: a mimic copies the player in its room, once, after its
        // moves are set; then it drops its gold, a move.
        if c.mimic && self.mimic_copy(region, slot, ev) && self.mimic_drop_gold(region, slot, ev) {
            left = left.saturating_sub(1);
            if left == 0 {
                return Some((0, full));
            }
        }
        // 2.7, 6: one goal for the whole turn, chosen after the top of the
        // turn and before its first decision (no roll).
        let goal = self
            .squares(region, slot)
            .and_then(|(grid, w, h)| self.choose_goal(region, slot, &grid, w, h));
        // 2.7: the turn's first decision alone takes the smartness checks
        // and their cast or use (magic 6.1 to 6.5), then the overburdened
        // drop, then readying. Whatever it did, the step choices after it
        // are not the turn's first step (6.5: an exit costs 1 or 3).
        let mut first = true;
        // Magic 6.3: casting takes the whole turn. 6.5: a use costs two
        // moves and the turn goes on with its later decisions (no drop, no
        // readying), ending with none left (4.3).
        let used = match self.creature_magic(region, slot, goal, ev) {
            Magic::None => false,
            Magic::Cast => return None,
            Magic::Used => {
                self.creature(region, slot)?;
                first = false;
                left = left.saturating_sub(2);
                if left == 0 {
                    return Some((0, full));
                }
                true
            }
        };
        // 8.1.2: the overburdened drop, after the healing die and the
        // smartness checks, is the turn's first action and uses one move;
        // the moves were set from the load before it. A drop that leaves no
        // move ends the turn, with no readying (combat 6.2): the weapon is
        // readied next turn. With moves left the turn goes on: readying,
        // then the steps.
        if !used && !hindered && self.overburdened_drop(region, slot, ev) {
            self.creature(region, slot)?; // its drop spell may have killed it
            first = false;
            left = left.saturating_sub(1);
            if left == 0 {
                return Some((0, full));
            }
        }
        // Combat 6.2: readying after the smartness checks, before the
        // first step; a move for each change.
        if !used && self.creature_ready(region, slot, ev) {
            first = false;
            left = left.saturating_sub(1);
            // 2.7: above Speed 0, readying with the last move ends the
            // turn there: no shot, no step choice or its rolls, no idle
            // move or its healing roll. Speed 0 keeps its one action.
            if left == 0 && c.speed > 0 {
                return Some((0, full));
            }
        }
        let start = self.creature(region, slot).map(|c| (c.x, c.y))?;
        let mut stood = vec![start];
        loop {
            // Combat 8.1: firing instead of a step ends the turn, whatever
            // the moves left (8.2: Dexterity / 8 shots with none).
            if self.creature_fires(region, slot, goal) {
                if let Some(Goal {
                    individual: Some(o), ..
                }) = goal
                {
                    self.fire(me, crate::combat::Aim::Individual(o.who), left, ev);
                }
                self.creature(region, slot)?;
                return Some((0, full));
            }
            let step = self.creature_step(region, slot, goal, start, first, &mut stood, &mut left, full, ev);
            first = false;
            match step {
                Stepped::Moved => left = left.saturating_sub(1),
                Stepped::Ended => break,
                Stepped::Stood if left == 0 => {
                    // 2.7.4: with no move left, the action is one idle move
                    // (magic 5.3.1: no roll drawn with full moves 0).
                    self.idle_moves(me, 1, full, ev);
                    self.creature(region, slot)?;
                    return Some((0, full));
                }
                Stepped::Stood => break,
            }
            if left == 0 {
                break;
            }
        }
        self.creature(region, slot)?;
        Some((left, full))
    }

    /// Magic 6.1, 6.2: the turn's first decision's smartness tests, each
    /// drawing its own check whatever the creature owns or targets. The
    /// attack test (every fighter) casts or uses a hurtful thing at a foe
    /// goal; unless it led to a cast or use, the help test (friends and
    /// enemies, fighter or slinker) casts or uses a helpful thing at a goal
    /// on the creature's side. A slinker neutral or thief takes neither.
    fn creature_magic(&mut self, region: u8, slot: usize, goal: Option<Goal>, ev: &mut Vec<Event>) -> Magic {
        let Some(c) = self.creature(region, slot).cloned() else {
            return Magic::None;
        };
        let individual = goal.and_then(|g| g.individual);
        if is_fighter(&c) {
            let target = individual.filter(|o| is_foe(&c, o));
            let m = self.smartness_test(region, slot, &c, target, true, ev);
            if m != Magic::None {
                return m;
            }
        }
        if matches!(c.strategy.alignment, Friend | Enemy) {
            let target = individual.filter(|o| !is_foe(&c, o));
            return self.smartness_test(region, slot, &c, target, false, ev);
        }
        Magic::None
    }

    /// Magic 6.1: the smartness check, a roll of 0 to 9 below Wisdom - 5;
    /// nothing drawn below Wisdom 6 (a fail) or above 14 (a pass).
    fn smartness_check(&mut self, wisdom: u8) -> bool {
        match crate::view::wits(wisdom) {
            crate::view::Wits::Smart => true,
            crate::view::Wits::Dumb => false,
            crate::view::Wits::Sometimes => self.rng.below(10) < u32::from(wisdom - 5),
        }
    }

    /// Magic 6.1, 6.3 to 6.5: one test. Its check is drawn; when it passes
    /// and `target` (the goal, of the side the test wants) is set, the
    /// creature casts its lowest-numbered fitting spell (Power after drift
    /// at least Wisdom), else uses its lowest-numbered fitting magic item
    /// that acts when used (2 x Power above Wisdom).
    fn smartness_test(
        &mut self,
        region: u8,
        slot: usize,
        c: &Creature,
        target: Option<Other>,
        foe: bool,
        ev: &mut Vec<Event>,
    ) -> Magic {
        let me = Who::Creature { region, slot };
        if !self.smartness_check(c.wisdom) {
            return Magic::None;
        }
        let Some(goal) = target else {
            return Magic::None;
        };
        let can_cast = c.power >= c.wisdom;
        let can_use = 2 * u16::from(c.power) > u16::from(c.wisdom);
        let mut owned: Vec<ThingId> = c
            .possessions
            .iter()
            .filter(|p| p.count > 0)
            .map(|p| p.thing)
            .collect();
        owned.sort_unstable();
        let find = |spell: bool| {
            owned
                .iter()
                .copied()
                .find(|&t| match self.thing(t).map(|t| &t.kind) {
                    Some(ThingKind::MagicSpell { action, .. }) => spell && fits(*action, foe),
                    Some(ThingKind::MagicItem {
                        action, on_use: true, ..
                    }) => !spell && fits(*action, foe),
                    _ => false,
                })
        };
        let spell = if can_cast { find(true) } else { None };
        let pick = spell.map(|t| (t, true)).or_else(|| {
            if can_use {
                find(false).map(|t| (t, false))
            } else {
                None
            }
        });
        let Some((thing, is_spell)) = pick else {
            return Magic::None;
        };
        // Magic 2.4: a creature aims at the square of its goal.
        let Some(aim) = self.aim_at(goal.who) else {
            return Magic::None;
        };
        if is_spell {
            self.cast(me, thing, aim, ev);
            Magic::Cast
        } else {
            self.use_item(me, thing, aim, ev);
            Magic::Used
        }
    }

    /// Magic 6.6, 2.3: a magic item a creature drops on `at` casts its drop
    /// spell on whoever else stands there (creatures 7.3: the player, say),
    /// else on the creature itself.
    fn creature_drop_spell(
        &mut self,
        region: u8,
        slot: usize,
        thing: ThingId,
        at: Location,
        ev: &mut Vec<Event>,
    ) {
        let Some(t) = self.thing(thing).cloned() else {
            return;
        };
        if let ThingKind::MagicItem {
            action,
            on_drop: true,
            ..
        } = t.kind
        {
            let me = Who::Creature { region, slot };
            let target = match at {
                Location::Room { room, x, y, .. } => self
                    .others_in_room(region, room, Some(me))
                    .into_iter()
                    .find(|o| (o.x, o.y) == (x, y))
                    .map_or(me, |o| o.who),
                _ => me,
            };
            self.run_spell(
                Spell {
                    by: me,
                    target,
                    source: SpellSource::Dropped,
                    thing,
                    action,
                    message: self.message(&t.spell_message),
                    at,
                    on: at,
                    stack: None,
                },
                ev,
            );
        }
    }

    /// Classifies every square of the creature's room for it.
    fn squares(&self, region: u8, slot: usize) -> Option<(Vec<Sq>, u8, u8)> {
        let c = self.creature(region, slot)?;
        let r = self.room(region, c.room)?;
        let (w, h) = (r.width, r.height);
        // A resident standing outside its room (bad data: the decoder and
        // a model-JSON bundle don't check it) has no squares: no steps,
        // no spell aimed from there.
        if c.x >= w || c.y >= h {
            return None;
        }
        let over = creatures::load(&self.adv, c) > creatures::capacity(c);
        let mut grid = vec![Sq::Closed; w as usize * h as usize];
        let me = Who::Creature { region, slot };
        let others = self.others_in_room(region, c.room, Some(me));
        // Combat 2.3: only a fighter owning a melee weapon strikes.
        let striker = is_fighter(c) && self.owned_melee(me).is_some();
        for y in 0..h {
            for x in 0..w {
                let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                let k = y as usize * w as usize + x as usize;
                if let Some(o) = others.iter().find(|o| o.x == x && o.y == y) {
                    if striker {
                        if let Some(cost) = strike_cost(c, o) {
                            grid[k] = Sq::Strike(o.who, cost);
                        }
                    }
                    continue;
                }
                let at = Location::Room {
                    region,
                    room: c.room,
                    x,
                    y,
                };
                // Encounters 6.4: an area's door item closes its square to
                // creatures wherever it lies; it is never a goal or an exit.
                if region == 0 && self.area_door(at).is_some() {
                    continue;
                }
                let top = r.items.iter().position(|it| it.x == x && it.y == y);
                let Some(i) = top else {
                    if !edge {
                        grid[k] = Sq::Open;
                    }
                    continue;
                };
                let it = &r.items[i];
                let Some(t) = self.thing(it.thing) else {
                    if !edge {
                        grid[k] = Sq::Open;
                    }
                    continue;
                };
                grid[k] = match &t.kind {
                    kind if inventory::carriable(kind) => {
                        let room_for = if it.thing == GOLD {
                            c.wealth < GOLD_LIMIT
                        } else {
                            creatures::count(c, it.thing) < inventory::limit(it.thing)
                        };
                        if !over && room_for && creatures::picks_up(c, it.thing, kind) {
                            Sq::Take(i)
                        } else {
                            Sq::Closed
                        }
                    }
                    ThingKind::Portal { access, .. }
                        if self.door_open_to(c, region, access, it.destination) =>
                    {
                        Sq::Door(i)
                    }
                    ThingKind::RoomFloor { .. } | ThingKind::Undefined | ThingKind::Unknown { .. }
                        if !edge =>
                    {
                        Sq::Open
                    }
                    _ => Sq::Closed,
                };
            }
        }
        // The creature's own square is where it starts, whatever lies there.
        grid[c.y as usize * w as usize + c.x as usize] = Sq::Open;
        Some((grid, w, h))
    }

    /// 5.3: same region, no forbidden spell, access as for players.
    fn door_open_to(&self, c: &Creature, region: u8, access: &Access, dest: Option<Destination>) -> bool {
        if !matches!(dest, Some(Destination::Room { region: r, .. }) if r == region) {
            return false;
        }
        match *access {
            Access::Anyone => true,
            Access::InvokeSpell { action } => !matches!(
                action.kind,
                SpellActionKind::ActivateAll | SpellActionKind::RidRoomOf | SpellActionKind::AddToRoom
            ),
            Access::OwnersOf { thing } => creatures::count(c, thing) > 0,
            Access::NonOwnersOf { thing } => creatures::count(c, thing) == 0,
        }
    }

    /// 6.2-6.4: the candidate with the lowest rank plus steps from the
    /// creature's square; individuals first (players, then creatures by
    /// slot), then the room's things in order; none under 200, no goal.
    fn choose_goal(&self, region: u8, slot: usize, grid: &[Sq], w: u8, _h: u8) -> Option<Goal> {
        let c = self.creature(region, slot)?;
        let me = Who::Creature { region, slot };
        let here = (c.x, c.y);
        let r = self.room(region, c.room)?;
        let mut best: Option<(u16, Goal)> = None;
        let mut offer = |score: u16, goal: Goal| {
            if best.is_none_or(|(b, _)| score < b) {
                best = Some((score, goal));
            }
        };
        for o in self.others_in_room(region, c.room, Some(me)) {
            let rank = rank_individual(c, &o);
            if rank != NONE {
                offer(
                    rank.saturating_add(steps(here, (o.x, o.y))),
                    Goal {
                        at: (o.x, o.y),
                        individual: Some(o),
                    },
                );
            }
        }
        let (exit, gold, treasure) = rank_things(c);
        for (i, it) in r.items.iter().enumerate() {
            let k = it.y as usize * w as usize + it.x as usize;
            let rank = match grid.get(k) {
                Some(Sq::Door(j)) if *j == i => exit,
                Some(Sq::Take(j)) if *j == i => {
                    if it.thing == GOLD {
                        gold
                    } else {
                        treasure
                    }
                }
                _ => NONE,
            };
            if rank != NONE {
                offer(
                    rank.saturating_add(steps(here, (it.x, it.y))),
                    Goal {
                        at: (it.x, it.y),
                        individual: None,
                    },
                );
            }
        }
        best.filter(|(score, _)| *score < NO_GOAL).map(|(_, g)| g)
    }

    /// One step (6.5) or an action that ends the turn (7, combat 2), with
    /// `left` of `full` moves left. With no move left, a step onto an
    /// ordinary square (not the goal's, an exit, a thing it takes or an
    /// individual it strikes) is cancelled after its rolls (2.7.3).
    #[allow(clippy::too_many_arguments)]
    fn creature_step(
        &mut self,
        region: u8,
        slot: usize,
        goal: Option<Goal>,
        start: (u8, u8),
        first_choice: bool,
        stood: &mut Vec<(u8, u8)>,
        left: &mut u8,
        full: u8,
        ev: &mut Vec<Event>,
    ) -> Stepped {
        let Some((grid, w, h)) = self.squares(region, slot) else {
            return Stepped::Ended;
        };
        let Some(c) = self.creature(region, slot).cloned() else {
            return Stepped::Ended;
        };
        let mut grid = grid;
        if let Some((k, i)) = self.goal_obstacle(region, slot, &c, goal, start, w) {
            grid[k] = Sq::Bump(i);
        }
        // 7.3: a friend beside the player it chose.
        if let Some(Goal {
            individual: Some(o), ..
        }) = goal
        {
            if steps((c.x, c.y), (o.x, o.y)) == 1
                && o.alignment.is_none()
                && c.strategy.alignment == Friend
                && self.friend_drop(region, slot, ev)
            {
                // 7.3: the gift uses a move and ends the turn; what is
                // left idles as after any other ending action.
                *left = left.saturating_sub(1);
                return Stepped::Ended;
            }
        }
        let target = goal.map_or(start, |g| g.at);
        // 6.5: an exit costs 4 on a step choice made as the turn's first
        // decision (2.7: scored from the square the turn began on, nothing
        // else done that turn), goal or not; on every other, the first
        // after an item use, a drop or readying included, 1 for a slinker,
        // 3 for a fighter. Speed 0 makes only the first.
        let exit_cost: u16 = if first_choice {
            4
        } else if is_fighter(&c) {
            3
        } else {
            1
        };
        let (_, gold_rank, treasure_rank) = rank_things(&c);
        let r = self.room(region, c.room).cloned();
        let mut best: Option<(u16, u8, u8, Sq)> = None;
        for d in STEP_DIRS {
            let (dx, dy) = d.delta();
            let (nx, ny) = (c.x as i16 + dx as i16, c.y as i16 + dy as i16);
            if !(0..w as i16).contains(&nx) || !(0..h as i16).contains(&ny) {
                continue;
            }
            let (nx, ny) = (nx as u8, ny as u8);
            let sq = grid[ny as usize * w as usize + nx as usize];
            if sq == Sq::Closed {
                continue;
            }
            let roll = self.rng.below(3) as u16;
            let cost = if first_choice && matches!(sq, Sq::Door(_)) {
                exit_cost
            } else if matches!(sq, Sq::Bump(_)) {
                // 5.1: the turn's starting square, so 6.5's 4 for a square
                // stood on this turn (not the goal's 1).
                4
            } else if goal.is_some_and(|g| g.at == (nx, ny)) {
                1
            } else {
                match sq {
                    Sq::Strike(_, cost) => cost,
                    Sq::Door(_) => exit_cost,
                    Sq::Take(i) => {
                        let gold = r.as_ref().is_some_and(|r| r.items[i].thing == GOLD);
                        (if gold { gold_rank } else { treasure_rank }) / 32
                    }
                    _ if stood.contains(&(nx, ny)) => 4,
                    _ => 2,
                }
            };
            let score = 3 * steps((nx, ny), target) + 5 * cost + 4 * roll;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, nx, ny, sq));
            }
        }
        let Some((_, nx, ny, sq)) = best else {
            return Stepped::Stood; // nowhere open: it stands (6.5)
        };
        if let Sq::Strike(target, _) = sq {
            // Combat 2.1, 2.6: an attack; a melee weapon owned but not
            // held is readied first, a move if the weapon in hand changes.
            let me = Who::Creature { region, slot };
            if self.held_melee(me).is_none() {
                if let Some(t) = self.owned_melee(me) {
                    if self.set_weapon(me, t) {
                        ev.push(Event::CreatureReadied {
                            region,
                            slot,
                            thing: t,
                        });
                        *left = left.saturating_sub(1);
                    }
                }
            }
            self.attack(me, target, *left, full, ev);
            // 2.5: attacking ends the turn.
            *left = 0;
            return Stepped::Ended;
        }
        if let Sq::Bump(i) = sq {
            // 5.1: it stays put, the obstacle's bump goes off on it, and
            // the move is spent; the turn goes on.
            self.creature_bump(region, slot, (nx, ny), i, ev);
            return if self.creature(region, slot).is_some() {
                Stepped::Moved
            } else {
                Stepped::Ended
            };
        }
        // 2.7.3: no move left for a step onto an ordinary square.
        if *left == 0 && sq == Sq::Open && goal.is_none_or(|g| g.at != (nx, ny)) {
            return Stepped::Stood;
        }
        stood.push((nx, ny));
        let from = Location::Room {
            region,
            room: c.room,
            x: c.x,
            y: c.y,
        };
        let to = Location::Room {
            region,
            room: c.room,
            x: nx,
            y: ny,
        };
        match sq {
            Sq::Door(i) => {
                self.creature_take_door(region, slot, to, i, ev);
                // 5.4: the door's step is spent and the turn ends; the
                // moves left start its next turn (none idle now).
                let carry = left.saturating_sub(1);
                *left = 0;
                if carry > 0 && self.creature(region, slot).is_some() {
                    self.creature_carried.push(CarriedMoves {
                        region,
                        slot,
                        moves: carry,
                        full,
                    });
                }
                Stepped::Ended
            }
            Sq::Take(i) => {
                // 7.5: it takes the thing from where it stands, and its
                // turn ends.
                self.creature_pick_up(region, slot, i, ev);
                Stepped::Ended
            }
            _ => {
                self.set_creature_xy(region, slot, nx, ny);
                ev.push(Event::CreatureMoved {
                    region,
                    slot,
                    from,
                    to,
                });
                Stepped::Moved
            }
        }
    }

    /// 5.1 (engine choice): for a creature that does not strike (combat
    /// 2.3) with an individual for its goal, the grid index and room item
    /// of the square that individual stands on, when its top thing is an
    /// obstacle or a custom obstacle and the creature began this turn on
    /// that square (`start`, shared after a door, 5.4). Closed otherwise:
    /// from beside the square, and on every other turn.
    fn goal_obstacle(
        &self,
        region: u8,
        slot: usize,
        c: &Creature,
        goal: Option<Goal>,
        start: (u8, u8),
        w: u8,
    ) -> Option<(usize, usize)> {
        let o = goal?.individual?;
        let me = Who::Creature { region, slot };
        if is_fighter(c) && self.owned_melee(me).is_some() {
            return None;
        }
        let Location::Room {
            region: rg,
            room,
            x,
            y,
        } = self.location(o.who).filter(|_| self.alive(o.who))?
        else {
            return None;
        };
        if (rg, room) != (region, c.room) || (x, y) != start {
            return None;
        }
        let r = self.room(region, room)?;
        let i = r.items.iter().position(|it| it.x == x && it.y == y)?;
        matches!(
            self.thing(r.items[i].thing).map(|t| &t.kind),
            Some(ThingKind::Obstacle { .. } | ThingKind::CustomObstacle { .. })
        )
        .then_some((y as usize * w as usize + x as usize, i))
    }

    /// 5.1: a creature bumps the obstacle at `at` (room item `index`),
    /// staying where it is: the bump spell, if any, acts on it, as a
    /// door's does (magic 6.6; a custom obstacle's only with its spell bit,
    /// movement 5.5), and an obstacle or custom obstacle with the
    /// disappearing bit vanishes (movement 5.9), as for a player's bump.
    fn creature_bump(&mut self, region: u8, slot: usize, at: (u8, u8), index: usize, ev: &mut Vec<Event>) {
        let Some(c) = self.creature(region, slot).cloned() else {
            return;
        };
        let Some(item) = self
            .room(region, c.room)
            .and_then(|r| r.items.get(index))
            .cloned()
        else {
            return;
        };
        let Some(t) = self.thing(item.thing).cloned() else {
            return;
        };
        let depth = self.depth_of(region, c.room, index);
        let me = Who::Creature { region, slot };
        let to = Location::Room {
            region,
            room: c.room,
            x: at.0,
            y: at.1,
        };
        ev.push(Event::CreatureBumped {
            region,
            slot,
            at: to,
            thing: item.thing,
        });
        // Magic 3.2, 3.13: the obstacle's square; for one on the wall
        // line, the bumper's own.
        let on = if self.inside(region, c.room, at.0, at.1) {
            to
        } else {
            Location::Room {
                region,
                room: c.room,
                x: c.x,
                y: c.y,
            }
        };
        let message = self.message(&t.spell_message);
        let spell = |source, action| Spell {
            by: me,
            target: me,
            source,
            thing: item.thing,
            action,
            message: message.clone(),
            at: to,
            on,
            stack: Some(index),
        };
        match t.kind {
            ThingKind::Obstacle {
                bump_invokes_spell,
                action,
                ..
            } => {
                if bump_invokes_spell {
                    self.run_spell(spell(SpellSource::Obstacle, action), ev);
                }
            }
            // Movement 5.5: the spell only with its bump bit, the
            // parameter by the placement choice.
            ThingKind::CustomObstacle { action, .. } if step::bump_runs_spell(&t) => {
                let action = step::custom_obstacle_action(&t, action, item.parameter);
                self.run_spell(spell(SpellSource::CustomObstacle, action), ev);
            }
            _ => {}
        }
        // Movement 5.9: bit 4 of the first property byte, the spell run
        // or not.
        if step::disappears(&t) {
            self.vanish(region, c.room, at, item.thing, depth, ev);
        }
    }

    fn set_creature_xy(&mut self, region: u8, slot: usize, x: u8, y: u8) {
        if let Some(c) = self.creature_mut(region, slot) {
            c.x = x;
            c.y = y;
        }
    }

    /// 7.5: gold adds to wealth (the rest stays); a treasure is taken.
    /// The creature stays where it is.
    fn creature_pick_up(&mut self, region: u8, slot: usize, index: usize, ev: &mut Vec<Event>) {
        let Some(room) = self.creature(region, slot).map(|c| c.room) else {
            return;
        };
        let Some(item) = self.room(region, room).and_then(|r| r.items.get(index)).cloned() else {
            return;
        };
        if item.thing == GOLD {
            let pile = Game::pile_size(&item);
            let wealth = self.creature(region, slot).map_or(0, |c| c.wealth);
            let amount = pile.min(GOLD_LIMIT - wealth);
            if let Some(c) = self.creature_mut(region, slot) {
                c.wealth += amount;
            }
            if amount < pile {
                self.set_pile(region, room, index, pile - amount);
            } else {
                self.remove_item(region, room, index);
            }
            ev.push(Event::CreatureGoldPickedUp { region, slot, amount });
        } else {
            // Inventory 2.7: the take adds the placed parameter, capped at
            // the thing's limit; a 0 is taken but owns nothing.
            self.remove_item(region, room, index);
            if let Some(c) = self.creature_mut(region, slot) {
                let n = inventory::take_count(creatures::count(c, item.thing), item.parameter, item.thing);
                for _ in 0..n {
                    add_possession(c, item.thing);
                }
            }
            ev.push(Event::CreaturePickedUp {
                region,
                slot,
                thing: item.thing,
            });
        }
    }

    /// 5.4, 5.5: through a door to a room of the same region.
    fn creature_take_door(
        &mut self,
        region: u8,
        slot: usize,
        door: Location,
        index: usize,
        ev: &mut Vec<Event>,
    ) {
        let Some(c) = self.creature(region, slot).cloned() else {
            return;
        };
        let Some(item) = self
            .room(region, c.room)
            .and_then(|r| r.items.get(index))
            .cloned()
        else {
            return;
        };
        let Some(Destination::Room { room, x, y, .. }) = item.destination else {
            return;
        };
        let Some(r) = self.room(region, room) else {
            self.remove_creature(region, slot, RemovalReason::Banished, ev);
            return;
        };
        if x >= r.width || y >= r.height {
            self.remove_creature(region, slot, RemovalReason::Banished, ev);
            return;
        }
        // Creatures 5.4: it lands on the destination, sharing it with
        // whoever stands there (capture.md 10.10.5).
        let (lx, ly) = (x, y);
        // Access "owners of" with "destroy needed thing" uses one up.
        if let Some(ThingKind::Portal {
            access: Access::OwnersOf { thing },
            destroy_needed_thing: true,
            ..
        }) = self.thing(item.thing).map(|t| t.kind.clone())
        {
            if let Some(cm) = self.creature_mut(region, slot) {
                if take_possession(cm, thing) {
                    ev.push(Event::CreatureUsedUp { region, slot, thing });
                }
            }
        }
        // Magic 6.6: a door's spell goes off for the creature passing.
        if let Some(t) = self.thing(item.thing).cloned() {
            if let ThingKind::Portal {
                access: Access::InvokeSpell { action },
                ..
            } = t.kind
            {
                let me = Who::Creature { region, slot };
                // Magic 3.2, 3.13: the portal's own square in the room
                // left; for one on the wall line, the creature's own.
                let on = match door {
                    Location::Room { x, y, .. } if !self.inside(region, c.room, x, y) => Location::Room {
                        region,
                        room: c.room,
                        x: c.x,
                        y: c.y,
                    },
                    _ => door,
                };
                self.run_spell(
                    Spell {
                        by: me,
                        target: me,
                        source: SpellSource::Portal,
                        thing: item.thing,
                        action,
                        message: self.message(&t.spell_message),
                        at: door,
                        on,
                        stack: Some(index),
                    },
                    ev,
                );
                if self.creature(region, slot).is_none() {
                    return;
                }
            }
        }
        if let Some(cm) = self.creature_mut(region, slot) {
            cm.room = room;
            cm.x = lx;
            cm.y = ly;
        }
        ev.push(Event::CreatureTookDoor {
            region,
            slot,
            from: door,
            to: Location::Room {
                region,
                room,
                x: lx,
                y: ly,
            },
        });
    }

    /// 8.1.1: where a creature standing on (x, y) drops a thing. Tries of
    /// two rolls, an offset (a roll of 0 to 2, less 1) and an axis (a roll
    /// of 0 or 1: 0 across, 1 down); an offset of 0 is its own square, no
    /// test; a try onto the room's outer ring or a square holding an
    /// obstacle (**Engine:** or a custom obstacle) fails and another is
    /// drawn; any other square takes it, individuals and things or not. A
    /// room whose inside is one square takes it there with no draw.
    pub(crate) fn drop_square(&mut self, region: u8, room: u8, x: u8, y: u8) -> (u8, u8) {
        let Some(r) = self.room(region, room) else {
            return (x, y);
        };
        let (w, h) = (r.width, r.height);
        if w <= 3 && h <= 3 {
            return (x, y);
        }
        loop {
            let offset = self.rng.below(3) as i16 - 1;
            let down = self.rng.below(2) == 1;
            if offset == 0 {
                return (x, y);
            }
            let (nx, ny) = if down {
                (x as i16, y as i16 + offset)
            } else {
                (x as i16 + offset, y as i16)
            };
            if nx <= 0 || ny <= 0 || nx >= w as i16 - 1 || ny >= h as i16 - 1 {
                continue;
            }
            let (nx, ny) = (nx as u8, ny as u8);
            let blocked = self.room(region, room).is_some_and(|r| {
                r.items.iter().any(|it| {
                    it.x == nx
                        && it.y == ny
                        && matches!(
                            self.thing(it.thing).map(|t| &t.kind),
                            Some(ThingKind::Obstacle { .. } | ThingKind::CustomObstacle { .. })
                        )
                })
            });
            if !blocked {
                return (nx, ny);
            }
        }
    }

    /// 4.5: a mimic with a living player in its room becomes that player's
    /// copy (the lowest-numbered such player): every rating, Constitution
    /// and magic defense included, the weapon held, the armor worn, what it
    /// carries and its picture; it keeps its own Life Force, place,
    /// strategy, name and gold. Its last-turn round becomes 0, a player's.
    /// **Engine:** once: the mimic flag is cleared. True if it copied.
    fn mimic_copy(&mut self, region: u8, slot: usize, ev: &mut Vec<Event>) -> bool {
        let Some(c) = self.creature(region, slot) else {
            return false;
        };
        let room = c.room;
        let Some((n, p)) = self.players.iter().enumerate().find(|(_, p)| {
            p.alive && matches!(p.at, Location::Room { region: r, room: m, .. } if r == region && m == room)
        }) else {
            return false;
        };
        let p = p.clone();
        let picture = crate::characters::picture_of(&self.adv, p.picture);
        let Some(cm) = self.creature_mut(region, slot) else {
            return false;
        };
        cm.constitution = p.constitution;
        cm.strength = p.strength;
        cm.dexterity = p.dexterity;
        cm.speed = p.speed;
        cm.wisdom = p.wisdom;
        cm.power = p.power;
        cm.size = p.size;
        cm.dodge = p.dodge;
        cm.parry = p.parry;
        cm.armor_skill = p.armor_skill;
        cm.melee = p.melee;
        cm.missile = p.missile;
        cm.magic_defense = p.magic_defense;
        cm.weapon = p.weapon.unwrap_or(0);
        cm.armor = p.armor.unwrap_or(0);
        cm.possessions.clear();
        for &t in &p.possessions {
            add_possession(cm, t);
        }
        if picture.is_some() {
            cm.picture = picture;
        }
        cm.last_turn_round = 0;
        cm.mimic = false;
        ev.push(Event::CreatureMimicked {
            region,
            slot,
            player: n,
        });
        true
    }

    /// 4.5: after the copy a mimic drops all its gold on its own square,
    /// as its turn's first action. True if it had gold.
    fn mimic_drop_gold(&mut self, region: u8, slot: usize, ev: &mut Vec<Event>) -> bool {
        let Some(c) = self.creature(region, slot).cloned() else {
            return false;
        };
        if c.wealth == 0 {
            return false;
        }
        if let Some(cm) = self.creature_mut(region, slot) {
            cm.wealth = 0;
        }
        self.put_gold(region, c.room, c.x, c.y, c.wealth);
        let at = Location::Room {
            region,
            room: c.room,
            x: c.x,
            y: c.y,
        };
        ev.push(Event::CreatureDropped {
            region,
            slot,
            thing: GOLD,
            amount: c.wealth,
            at: Some(at),
        });
        true
    }

    /// 8.1: one drop a turn while overburdened (8.1.2: Speed above 0 and
    /// a load above half the capacity; the caller checks no foe is
    /// beside): all its gold, else its lowest-numbered treasure or magic
    /// item, onto 8.1.1's square. True if it dropped.
    fn overburdened_drop(&mut self, region: u8, slot: usize, ev: &mut Vec<Event>) -> bool {
        let Some(c) = self.creature(region, slot).cloned() else {
            return false;
        };
        let (load, cap) = (creatures::load(&self.adv, &c), creatures::capacity(&c));
        if c.speed == 0 || load * 2 <= cap {
            return false;
        }
        let mut owned: Vec<ThingId> = c
            .possessions
            .iter()
            .filter(|p| p.count > 0)
            .map(|p| p.thing)
            .filter(|&t| {
                t != GOLD
                    && matches!(
                        self.thing(t).map(|t| &t.kind),
                        Some(ThingKind::MagicItem { .. } | ThingKind::Treasure { .. })
                    )
            })
            .collect();
        owned.sort_unstable();
        let (thing, amount) = if c.wealth > 0 {
            (GOLD, c.wealth)
        } else if let Some(&t) = owned.first() {
            (t, 1)
        } else {
            return false;
        };
        if let Some(cm) = self.creature_mut(region, slot) {
            if thing == GOLD {
                cm.wealth -= amount;
            } else {
                take_possession(cm, thing);
            }
        }
        let vanishes = matches!(
            self.thing(thing).map(|t| &t.kind),
            Some(ThingKind::Treasure {
                disappears_when_dropped: true,
                ..
            })
        ) || self.used_up_by_drop(thing);
        // 8.1.1: the square's pairs are drawn for gold and a treasure alike.
        let (x, y) = self.drop_square(region, c.room, c.x, c.y);
        let at = Location::Room {
            region,
            room: c.room,
            x,
            y,
        };
        if !vanishes {
            if thing == GOLD {
                self.put_gold(region, c.room, x, y, amount);
            } else {
                self.put_on_top(region, c.room, x, y, thing, 1);
            }
        }
        ev.push(Event::CreatureDropped {
            region,
            slot,
            thing,
            amount,
            at: (!vanishes).then_some(at),
        });
        self.creature_drop_spell(region, slot, thing, at, ev);
        true
    }

    /// Combat 8.1: whether the creature fires now instead of stepping
    /// (asked before every step): it holds a missile weapon, its goal is an
    /// individual within the weapon's range (the larger of the steps across
    /// and down), no aggressive individual or player that is its foe stands
    /// on one of the 4 squares beside it, and none of the line of fire's 19
    /// points (`combat::line_of_fire`) falls on a wall or obstacle.
    /// **Engine:** and the goal is its foe (creatures 7.4), so a slinker
    /// friend whose goal is the player doesn't shoot it.
    fn creature_fires(&self, region: u8, slot: usize, goal: Option<Goal>) -> bool {
        let Some(Goal {
            individual: Some(o), ..
        }) = goal
        else {
            return false;
        };
        let me = Who::Creature { region, slot };
        let (Some(c), Some((_, ws, _))) = (self.creature(region, slot), self.held_missile(me)) else {
            return false;
        };
        let (dx, dy) = (o.x as i32 - c.x as i32, o.y as i32 - c.y as i32);
        let n = dx.abs().max(dy.abs());
        if n == 0 || n > ws.range.unwrap_or(0) as i32 || !is_foe(c, &o) || self.threatened(c, me) {
            return false;
        }
        combat::line_of_fire(dx, dy).iter().all(|&(sx, sy)| {
            let (x, y) = (c.x as i32 + sx, c.y as i32 + sy);
            (0..=255).contains(&x)
                && (0..=255).contains(&y)
                && self.missile_passes(region, c.room, x as u8, y as u8)
        })
    }

    /// Combat 6.2, 8.1: an aggressive individual or a player that is the
    /// creature's foe on one of the 4 squares beside it.
    fn threatened(&self, c: &Creature, me: Who) -> bool {
        let Who::Creature { region, .. } = me else {
            return false;
        };
        self.others_in_room(region, c.room, Some(me)).iter().any(|o| {
            steps((o.x, o.y), (c.x, c.y)) == 1 && (o.alignment.is_none() || o.aggressive) && is_foe(c, o)
        })
    }

    /// Combat 6.2 (creatures 8.2): with an aggressive foe or a player foe
    /// on one of the 4 squares beside it, an owned melee weapon it doesn't
    /// hold; with none beside it, an owned missile weapon; the
    /// lowest-numbered. True if the weapon in hand changed (a move).
    fn creature_ready(&mut self, region: u8, slot: usize, ev: &mut Vec<Event>) -> bool {
        let Some(c) = self.creature(region, slot).cloned() else {
            return false;
        };
        let me = Who::Creature { region, slot };
        let threatened = self.threatened(&c, me);
        let mut weapons: Vec<ThingId> = c
            .possessions
            .iter()
            .filter(|p| p.count > 0)
            .map(|p| p.thing)
            .collect();
        if c.weapon != 0 {
            weapons.push(c.weapon);
        }
        weapons.sort_unstable();
        weapons.dedup();
        let find = |missile: bool| {
            weapons.iter().copied().find(|&t| {
                matches!(
                    (self.thing(t).map(|t| &t.kind), missile),
                    (Some(ThingKind::MissileWeapon { .. }), true)
                        | (Some(ThingKind::MeleeWeapon { .. }), false)
                )
            })
        };
        let holds_melee = matches!(
            self.thing(c.weapon).map(|t| &t.kind),
            Some(ThingKind::MeleeWeapon { .. })
        );
        let pick = match (threatened, holds_melee) {
            (true, true) => None,
            (true, false) => find(false),
            (false, _) => find(true),
        };
        match pick {
            Some(t) if self.set_weapon(me, t) => {
                ev.push(Event::CreatureReadied {
                    region,
                    slot,
                    thing: t,
                });
                true
            }
            _ => false,
        }
    }

    /// 7.3: the lowest-numbered magic item, else treasure, onto 8.1.1's
    /// square around the giver. True if it dropped one (which ends its
    /// turn).
    fn friend_drop(&mut self, region: u8, slot: usize, ev: &mut Vec<Event>) -> bool {
        let Some(c) = self.creature(region, slot).cloned() else {
            return false;
        };
        let mut items: Vec<ThingId> = c
            .possessions
            .iter()
            .filter(|p| p.count > 0)
            .map(|p| p.thing)
            .filter(|&t| t != GOLD)
            .collect();
        items.sort_unstable();
        // 7.3: its lowest-numbered magic item, else treasure.
        let of = |magic: bool| {
            items
                .iter()
                .copied()
                .find(|&t| match self.thing(t).map(|t| &t.kind) {
                    Some(ThingKind::MagicItem { .. }) => magic,
                    Some(ThingKind::Treasure { .. }) => !magic,
                    _ => false,
                })
        };
        let Some(thing) = of(true).or_else(|| of(false)) else {
            return false;
        };
        // 7.3: the overburdened drop's square (8.1.1), around the giver.
        let spot = self.drop_square(region, c.room, c.x, c.y);
        if let Some(cm) = self.creature_mut(region, slot) {
            take_possession(cm, thing);
        }
        // The same action as the overburdened drop (7.3): a treasure that
        // disappears when dropped, or one used up by its drop spell (magic
        // 3), never lands.
        let vanishes = matches!(
            self.thing(thing).map(|t| &t.kind),
            Some(ThingKind::Treasure {
                disappears_when_dropped: true,
                ..
            })
        ) || self.used_up_by_drop(thing);
        if !vanishes {
            self.put_on_top(region, c.room, spot.0, spot.1, thing, 1);
        }
        let at = Location::Room {
            region,
            room: c.room,
            x: spot.0,
            y: spot.1,
        };
        ev.push(Event::CreatureDropped {
            region,
            slot,
            thing,
            amount: 1,
            at: (!vanishes).then_some(at),
        });
        self.creature_drop_spell(region, slot, thing, at, ev);
        true
    }
}
