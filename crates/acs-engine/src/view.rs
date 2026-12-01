// SPDX-License-Identifier: GPL-3.0-or-later

//! What a front end shows: read-only questions about a [`Game`], answered
//! by the rules, so a client draws the engine's answers instead of working
//! them out itself. Nothing here changes the game or rolls.

use crate::characters::{mark, Mark, Rating};
use crate::game::{Game, Newcomer, Player, MAX_PLAYERS};
use crate::inventory::{self, GOLD};
use crate::magic::cast_chance;
use crate::stores::{buy_price, offered, sell_offer, value};
use crate::{DropRefusal, Location, ReadyRefusal, StoreRefusal, Who};
use acs_core::model::{Creature, ThingId, ThingKind};
use serde::{Deserialize, Serialize};

/// One thing on the open store's shelves (stores 2.7, 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuyOffer {
    pub thing: ThingId,
    /// How many the shelf holds.
    pub count: u8,
    pub price: i32,
    /// Why `Command::Buy` would be refused, if it would.
    pub refusal: Option<StoreRefusal>,
    /// False when the buyer is at the thing's carry limit: the purchase
    /// goes ahead and the thing is lost (4.4).
    pub kept: bool,
}

/// One thing the player carries that the store would buy (stores 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SellOffer {
    pub thing: ThingId,
    /// How many the player has.
    pub owned: u16,
    /// What the store pays for one (5.1).
    pub offer: i32,
}

/// The open store as its visitor sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreOffers {
    pub player: usize,
    pub region: u8,
    /// The visitor's gold.
    pub gold: u16,
    /// What is for sale, in thing order; only things the store offers
    /// (2.7) and has in stock.
    pub buy: Vec<BuyOffer>,
    /// What the visitor could sell, in thing order.
    pub sell: Vec<SellOffer>,
}

/// What the menu's FIRE does for a player now (combat 8.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FireMenu {
    /// On the world map: FIRE goes at once, and is refused there (8.8.5).
    Map,
    /// Holding a missile weapon: the target cursor (8.8.3).
    Held,
    /// Holding none: the menu of NONE and these, the missile weapons
    /// owned, in thing order (8.8.4).
    Choose(Vec<ThingId>),
}

impl Newcomer {
    /// The name the newcomer joins under, as asked (characters 5 may
    /// still fold it).
    pub fn name(&self) -> &str {
        match self {
            Newcomer::Join(s) => &s.name,
            Newcomer::Create { create, .. } => create,
            Newcomer::Rejoin { rejoin } => &rejoin.name,
        }
    }
}

impl Game {
    /// The "Add Someone" waiting for the round's end (characters 6.2,
    /// 6.4): the round's first, the only one it takes; a later request
    /// that round changes nothing, so a client offers none while this is
    /// `Some`.
    pub fn pending_add(&self) -> Option<&Newcomer> {
        self.adds.first()
    }

    /// Whether a newcomer would be taken if the round ended now: fewer
    /// than `MAX_PLAYERS` live (characters 6.1). The engine decides at the
    /// round's end, so a request is still taken while this is false (a
    /// player may die or retire first).
    pub fn room_for_newcomer(&self) -> bool {
        self.players().iter().filter(|p| p.alive).count() < MAX_PLAYERS
    }

    /// Whether an aggressive creature not a Friend stands beside `player`
    /// (creatures 2.6): what halves a turn's bar when the turn starts
    /// there. During a player's own turn only that player moves, so this
    /// is the turn's start unless the player has stepped since.
    pub fn is_hindered(&self, player: usize) -> bool {
        player < self.players().len() && self.hindered(player)
    }

    /// Why `Command::Ready` of `thing` by `player` would be refused, if
    /// it would (inventory 4): the engine's own check.
    pub fn ready_refusal(&self, player: usize, thing: ThingId) -> Option<ReadyRefusal> {
        if player >= self.players().len() {
            return Some(ReadyRefusal::NotCarried);
        }
        self.ready_slot(player, thing).err()
    }

    /// Why `Command::Drop` of `thing` by `player` would be refused
    /// whatever the square (inventory 5.2), if it would: the engine's own
    /// check. The square's refusals (a wall, an obstacle) depend on the
    /// direction chosen and come with the command. Gold: whether the
    /// player has any.
    pub fn drop_refusal(&self, player: usize, thing: ThingId) -> Option<DropRefusal> {
        let Some(p) = self.players().get(player) else {
            return Some(DropRefusal::NotCarried);
        };
        if thing == GOLD {
            return (p.gold == 0).then_some(DropRefusal::NotCarried);
        }
        self.drop_refusal_of(player, thing)
    }

    /// What the menu's FIRE does for `player` now (combat 8.8).
    pub fn fire_menu(&self, player: usize) -> FireMenu {
        let Some(p) = self.players().get(player) else {
            return FireMenu::Choose(Vec::new());
        };
        if !matches!(p.at, Location::Room { .. }) {
            return FireMenu::Map;
        }
        if self.held_missile(Who::Player { player }).is_some() {
            return FireMenu::Held;
        }
        let mut owned: Vec<ThingId> = p
            .possessions
            .iter()
            .copied()
            .filter(|&t| self.fire_choice_ok(player, t))
            .collect();
        owned.sort_unstable();
        owned.dedup();
        FireMenu::Choose(owned)
    }

    /// Whether `at` is a square a player can stand on: on the world map, or
    /// inside a room that exists and isn't deleted (for tool placements).
    pub fn is_square(&self, at: Location) -> bool {
        match at {
            Location::World { x, y } => self.on_map(x, y),
            Location::Room { region, room, x, y } => self
                .room(region, room)
                .is_some_and(|r| x < r.width && y < r.height),
        }
    }

    /// Whether a store stands in any room of `region` (stores 3), so its
    /// stock is something a player can see.
    pub fn has_store(&self, region: u8) -> bool {
        let adv = self.adventure();
        self.region(region).is_some_and(|r| {
            r.rooms.iter().filter(|room| !room.deleted).any(|room| {
                room.items.iter().any(|it| {
                    adv.things
                        .get((it.thing as usize).wrapping_sub(1))
                        .is_some_and(|t| matches!(t.kind, ThingKind::Store { .. }))
                })
            })
        })
    }

    /// The open store's shelves and offers, or `None` when no store is open.
    pub fn store_offers(&self) -> Option<StoreOffers> {
        let visit = self.store_visit()?;
        let p = &self.players()[visit.player];
        let adv = self.adventure();
        let buy = self
            .stock(visit.region)
            .iter()
            .filter(|s| s.count > 0 && offered(adv, s.thing))
            .filter_map(|s| {
                let price = buy_price(adv, s.thing)?;
                let refusal = ((p.gold as i32) < price).then_some(StoreRefusal::NotEnoughGold);
                Some(BuyOffer {
                    thing: s.thing,
                    count: s.count,
                    price,
                    refusal,
                    kept: p.count(s.thing) < inventory::limit(s.thing),
                })
            })
            .collect();
        let mut goods = p.possessions.clone();
        goods.sort_unstable();
        goods.dedup();
        let sell = goods
            .into_iter()
            .filter_map(|thing| {
                let value = value(adv, thing)?;
                Some(SellOffer {
                    thing,
                    owned: p.count(thing),
                    offer: sell_offer(value, p.wisdom),
                })
            })
            .collect();
        Some(StoreOffers {
            player: visit.player,
            region: visit.region,
            gold: p.gold,
            buy,
            sell,
        })
    }

    /// The chance in percent that `player` casting the spell `thing` now
    /// works (magic 4.1), or `None` when `thing` is not a spell. A summons
    /// into a full region still fails whatever this says (3.2).
    pub fn cast_chance(&self, player: usize, thing: ThingId) -> Option<u8> {
        let p = self.players().get(player)?;
        match self
            .adventure()
            .things
            .get((thing as usize).wrapping_sub(1))?
            .kind
        {
            ThingKind::MagicSpell { power: cost, .. } => Some(cast_chance(p.power, cost)),
            _ => None,
        }
    }

    /// The live creatures in room `room` of `region`, with their slots.
    pub fn residents_in(&self, region: u8, room: u8) -> impl Iterator<Item = (usize, &Creature)> {
        (0..self.slots(region))
            .filter_map(move |s| self.creature(region, s).map(|c| (s, c)))
            .filter(move |(_, c)| c.room == room)
    }
}

impl Player {
    /// A rating as the profile shows it (characters 4).
    pub fn rating(&self, rating: Rating) -> u16 {
        use Rating::*;
        (match rating {
            Constitution => self.constitution,
            LifeForce => self.life_force,
            Wisdom => self.wisdom,
            Power => self.power,
            Strength => self.strength,
            Size => self.size,
            Dexterity => self.dexterity,
            ArmorSkill => self.armor_skill,
            Missile => self.missile,
            Dodge => self.dodge,
            Melee => self.melee,
            Parry => self.parry,
            Speed => self.speed,
            Gold => return self.gold,
        }) as u16
    }

    /// The profile's mark beside a rating (characters 4.1).
    pub fn mark(&self, rating: Rating) -> Option<Mark> {
        mark(rating, self.rating(rating))
    }
}

/// How often a creature's smartness check passes (magic 6, the check
/// before a creature casts): what a client labels instead of reading
/// Wisdom against the thresholds itself (client 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wits {
    /// Wisdom over 14: always.
    Smart,
    /// Wisdom under 6: never.
    Dumb,
    /// 6 to 14: (Wisdom - 5) x 10 percent of the time.
    Sometimes,
}

/// The [`Wits`] of a creature with this Wisdom.
pub fn wits(wisdom: u8) -> Wits {
    match wisdom {
        w if w > 14 => Wits::Smart,
        w if w < 6 => Wits::Dumb,
        _ => Wits::Sometimes,
    }
}
