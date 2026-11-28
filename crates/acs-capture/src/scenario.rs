// SPDX-License-Identifier: GPL-3.0-or-later

//! Scenario adventures, written byte by byte from our layout constants with
//! the same builder the synthetic tests use. Nothing here comes from a real
//! adventure; the pictures are plain marker patterns of our own.

#[path = "../../acs-core/tests/common/mod.rs"]
mod common;

use acs_core::layout::{creatures as cr, world_map as wm, Layout};
use acs_core::{Image, Platform};
use common::{Fixture, RegionSpec, RoomSpec};

/// Marker colours (C64 colour codes): background, 1, 2 and 3 (3 only 0..7).
pub const PALETTE: [u8; 4] = [0x00, 0x01, 0x02, 0x05];

/// Pictures we draw: a blank floor, a wall pattern, and solid creature
/// pictures, so a character shows as a 16 x 16 block of colour 3.
pub const PIC_FLOOR: usize = 0;
pub const PIC_WALL: usize = 1;
/// A solid colour-2 square: a landmark that shows where the view is.
pub const PIC_MARKER: usize = 2;
/// The map door: a solid colour-1 square.
pub const PIC_DOOR: usize = 3;
/// A second landmark: colour 2 in the top half only (a 16 x 8 box), so the
/// observer can tell it from the first.
pub const PIC_MARKER2: usize = 4;
/// A third landmark: colour 2 in the left half only (an 8 x 16 box).
pub const PIC_MARKER3: usize = 5;

/// A player of our own, written as retired player 1 so the start-up screen
/// offers it (docs/capture.md section 8). The program rolls the stats of a
/// new player; this one has the stats we choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub name: String,
    pub constitution: u8,
    pub life_force: u8,
    pub strength: u8,
    pub dexterity: u8,
    pub speed: u8,
    pub wisdom: u8,
    pub power: u8,
    pub size: u8,
    pub dodge: u8,
    pub parry: u8,
    /// Armor skill (record byte 8; 0 in every scenario before the combat
    /// captures).
    pub armor_skill: u8,
    pub melee: u8,
    pub missile: u8,
    /// Weapons and armor of ours it owns, holds and wears, and its magic
    /// defense (the combat captures, docs/capture.md 10.15).
    pub gear: Gear,
    /// Gold carried (record bytes 0x12-0x13; a player's purse).
    pub gold: u16,
    /// Treasures of ours it owns, to sell (things `GOODS`..; the store
    /// captures, docs/capture.md 10.17).
    pub goods: Vec<Ware>,
}

/// A treasure of ours for the store captures: its value in gold and how
/// many (1..3; things 1-32 take counts). `V` or `VxN`; a value above 255
/// must be a multiple of 20 (stored x20), at most 5,100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ware {
    pub value: u16,
    pub count: u8,
}

impl Ware {
    pub fn parse(spec: &str) -> Result<Ware, String> {
        let (v, n) = spec.split_once('x').unwrap_or((spec, "1"));
        let value: u16 = v.trim().parse().map_err(|_| format!("{spec}: bad value"))?;
        let count: u8 = n.trim().parse().map_err(|_| format!("{spec}: bad count"))?;
        if !(1..=3).contains(&count) {
            return Err(format!("{spec}: a count of 1..3"));
        }
        value_bytes(value)?;
        Ok(Ware { value, count })
    }

    pub fn list(spec: &str) -> Result<Vec<Ware>, String> {
        spec.split('+')
            .filter(|s| !s.is_empty())
            .map(Ware::parse)
            .collect()
    }
}

/// A treasure's value as its first property byte's x20 bit and the value
/// byte: x1 up to 255, else x20 for multiples of 20 up to 5,100.
pub fn value_bytes(v: u16) -> Result<(u8, u8), String> {
    match v {
        0..=255 => Ok((0, v as u8)),
        _ if v % 20 == 0 && v <= 5100 => Ok((0x80, (v / 20) as u8)),
        _ => Err(format!("value {v}: up to 255, or a multiple of 20 up to 5100")),
    }
}

/// Sets the count (1..3) of thing `n` (1..=32) in a 14-byte possession
/// bitmap: 2 bits each, four to a byte, high bits first.
pub fn own_count(bits: &mut [u8], n: u8, count: u8) {
    assert!((1..=32).contains(&n) && count <= 3, "thing {n} x{count}");
    let i = n as usize - 1;
    bits[i / 4] |= count << (6 - 2 * (i % 4));
}

/// The first master thing slot of the store's stock (things 1..) and of
/// the player's goods to sell (things 13..); both treasures.
pub const STOCK: u8 = 1;
pub const GOODS: u8 = 13;
/// The store (type 12), the one every adventure has (docs/rules/stores.md).
pub const STORE: u8 = 83;

/// One of our weapons or armor (things `BLADE`, `BOW`, `MAIL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kit {
    Blade,
    Bow,
    Mail,
}

impl Kit {
    pub fn thing(self) -> u8 {
        match self {
            Kit::Blade => BLADE,
            Kit::Bow => BOW,
            Kit::Mail => MAIL,
        }
    }

    fn parse(t: &str) -> Result<Kit, String> {
        match t {
            "blade" => Ok(Kit::Blade),
            "bow" => Ok(Kit::Bow),
            "mail" | "armor" => Ok(Kit::Mail),
            _ => Err(format!("{t}: blade, bow or mail")),
        }
    }
}

/// What an individual of ours has of our kit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gear {
    /// Owned (held and worn ones too).
    pub own: Vec<Kit>,
    /// The weapon in hand (record byte 0x14).
    pub hold: Option<Kit>,
    /// The armor worn (record byte 0x15).
    pub wear: bool,
    /// Magic defense 0..3 (record byte 0 bits 6-7).
    pub magic_defense: u8,
}

impl Gear {
    /// Everything owned, held and worn, once each.
    pub fn owned(&self) -> Vec<Kit> {
        let mut v: Vec<Kit> = Vec::new();
        for k in self
            .own
            .iter()
            .copied()
            .chain(self.hold)
            .chain(self.wear.then_some(Kit::Mail))
        {
            if !v.contains(&k) {
                v.push(k);
            }
        }
        v
    }
}

/// The stats of one of our weapons or armor, the same for everyone who has
/// it: `key=value` pairs `power`, `adj` (attack adjustment, a multiple of
/// 5: -35..40 for weapons, -65..10 for armor), `break` (0..15 percent),
/// `range` (bow, 2..9), `magic` and `once` (disappears after use; 0 or 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KitSpec {
    pub power: u8,
    pub adj: i8,
    pub break_chance: u8,
    pub range: u8,
    pub magic: bool,
    pub once: bool,
    /// Usable by anyone (the extended record's bit 6); 0 makes it the
    /// owner's only, like a creature's claws (docs/capture.md 10.43).
    pub anyone: bool,
}

impl KitSpec {
    /// The defaults: power 10 (armor 2), adjustment 0, no break chance,
    /// range 5, not magic, kept after use.
    pub fn default_for(kit: Kit) -> KitSpec {
        KitSpec {
            power: if kit == Kit::Mail { 2 } else { 10 },
            adj: 0,
            break_chance: 0,
            range: 5,
            magic: false,
            once: false,
            anyone: true,
        }
    }

    pub fn parse(kit: Kit, spec: &str) -> Result<KitSpec, String> {
        let mut s = KitSpec::default_for(kit);
        for kv in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').ok_or(format!("{kv}: want key=value"))?;
            let n: i16 = v.parse().map_err(|_| format!("{kv}: bad number"))?;
            let flag = || match n {
                0 | 1 => Ok(n == 1),
                _ => Err(format!("{kv}: 0 or 1")),
            };
            match k {
                "power" => s.power = n.clamp(0, 31) as u8,
                "adj" => s.adj = n.clamp(-65, 40) as i8,
                "break" => s.break_chance = n.clamp(0, 15) as u8,
                "range" => s.range = n.clamp(2, 9) as u8,
                "magic" => s.magic = flag()?,
                "once" => s.once = flag()?,
                "anyone" => s.anyone = flag()?,
                _ => return Err(format!("{k}: power, adj, break, range, magic, once or anyone")),
            }
        }
        s.check(kit)?;
        Ok(s)
    }

    fn check(&self, kit: Kit) -> Result<(), String> {
        let (lo, hi) = if kit == Kit::Mail { (-65, 10) } else { (-35, 40) };
        if self.adj % 5 != 0 || !(lo..=hi).contains(&self.adj) {
            return Err(format!("adj {}: a multiple of 5 in {lo}..{hi}", self.adj));
        }
        if kit == Kit::Bow && self.power > 15 {
            return Err(format!("bow power {}: at most 15", self.power));
        }
        Ok(())
    }

    /// The four property bytes and the three of the extended record
    /// `record` (docs/format-notes.md): type 3, 4 or 5 with the "disappears"
    /// bit, weight 5, value 10; power (a bow's range above it), the
    /// adjustment code and break chance, then magic, usable by anyone and
    /// the door picture.
    fn bytes(&self, kit: Kit, record: u8) -> ([u8; 4], [u8; 3]) {
        let (code, base) = match kit {
            Kit::Bow => (0x03, -35),
            Kit::Blade => (0x04, -35),
            Kit::Mail => (0x05, -65),
        };
        let props = [code | u8::from(self.once) << 4, 5, 10, record];
        let e0 = match kit {
            Kit::Bow => (self.range - 2) << 5 | (self.power & 0x0F),
            _ => self.power & 0x1F,
        };
        let adj = ((self.adj as i16 - base) / 5) as u8;
        let e1 = adj << 4 | (self.break_chance & 0x0F);
        let e2 = u8::from(self.magic) << 7 | u8::from(self.anyone) << 6 | PIC_DOOR as u8;
        (props, [e0, e1, e2])
    }
}

impl Default for Player {
    /// The stats the program rolled for move-basic's player.
    fn default() -> Self {
        Player {
            name: "T".into(),
            constitution: 11,
            life_force: 11,
            strength: 9,
            dexterity: 13,
            speed: 6,
            wisdom: 13,
            power: 13,
            size: 9,
            dodge: 30,
            parry: 26,
            armor_skill: 0,
            melee: 31,
            missile: 22,
            gear: Gear::default(),
            gold: 0,
            goods: Vec::new(),
        }
    }
}

impl Player {
    /// Applies `key=value` pairs separated by commas (con, lf, str, dex,
    /// spd, wis, pow, size, dodge, parry, armor, melee, missile, name; and
    /// the kit: `own=blade+bow+mail`, `hold=blade` or `bow`, `wear=mail`,
    /// `md=0..3` magic defense; `gold=N`; `goods=V+VxN` treasures of these
    /// values to sell, things `GOODS`..).
    pub fn with(mut self, spec: &str) -> Result<Self, String> {
        for kv in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').ok_or(format!("{kv}: want key=value"))?;
            match k {
                "name" => {
                    self.name = v.to_string();
                    continue;
                }
                "own" => {
                    self.gear.own = v.split('+').map(Kit::parse).collect::<Result<_, _>>()?;
                    continue;
                }
                "hold" => {
                    let kit = Kit::parse(v)?;
                    if kit == Kit::Mail {
                        return Err(format!("{kv}: a weapon (blade or bow)"));
                    }
                    self.gear.hold = Some(kit);
                    continue;
                }
                "wear" => {
                    if Kit::parse(v)? != Kit::Mail {
                        return Err(format!("{kv}: only mail is worn"));
                    }
                    self.gear.wear = true;
                    continue;
                }
                "md" => {
                    self.gear.magic_defense = match v.parse::<u8>() {
                        Ok(n) if n <= 3 => n,
                        _ => return Err(format!("{kv}: 0..3")),
                    };
                    continue;
                }
                "gold" => {
                    self.gold = match v.parse::<u16>() {
                        Ok(n) if n <= 25_000 => n,
                        _ => return Err(format!("{kv}: 0..25000")),
                    };
                    continue;
                }
                "goods" => {
                    self.goods = Ware::list(v)?;
                    if self.goods.len() > 12 {
                        return Err(format!("{kv}: at most 12"));
                    }
                    continue;
                }
                _ => {}
            }
            let n: u8 = v.parse().map_err(|_| format!("{kv}: bad number"))?;
            let (field, max) = match k {
                "con" => (&mut self.constitution, 63),
                "lf" => (&mut self.life_force, 63),
                "str" => (&mut self.strength, 31),
                "dex" => (&mut self.dexterity, 31),
                "spd" => (&mut self.speed, 15),
                "wis" => (&mut self.wisdom, 31),
                "pow" => (&mut self.power, 127),
                "size" => (&mut self.size, 31),
                "dodge" => (&mut self.dodge, 127),
                "parry" => (&mut self.parry, 127),
                "armor" => (&mut self.armor_skill, 127),
                "melee" => (&mut self.melee, 127),
                "missile" => (&mut self.missile, 127),
                _ => return Err(format!("{k}: unknown stat")),
            };
            if n > max {
                return Err(format!("{kv}: at most {max}"));
            }
            *field = n;
        }
        Ok(self)
    }

    /// The 37-byte record, laid out as the decoder reads creature records.
    /// Byte 1 bit 6 is set as in the records the program wrote for its own
    /// players (meaning unknown). The player stands on the map start cell
    /// with nothing carried; the first master creature picture.
    pub fn record(&self, start: (u8, u8)) -> [u8; 37] {
        let mut r = [0u8; 37];
        r[0x00] = self.constitution;
        r[0x01] = 0x40 | self.strength;
        r[0x02] = self.dexterity;
        r[0x03] = self.life_force;
        r[0x04] = self.speed; // alignment 0 (thief), not aggressive or brave
        r[0x05] = self.power;
        r[0x06] = self.dodge;
        r[0x07] = self.parry;
        r[0x08] = self.armor_skill;
        r[0x09] = self.melee;
        r[0x0A] = self.missile;
        r[0x0D] = start.0;
        r[0x0E] = start.1;
        r[0x0F] = self.size;
        r[0x11] = self.wisdom;
        r[0x16] = 64 + 2;
        // The kit: magic defense in byte 0's top bits, owned things in the
        // possession bits (things 33-80 from byte 0x1F), the weapon held
        // and the armor worn.
        r[0x00] |= self.gear.magic_defense << 6;
        for k in self.gear.owned() {
            own(&mut r, k.thing());
        }
        if let Some(k) = self.gear.hold {
            r[0x14] = k.thing();
        }
        if self.gear.wear {
            r[0x15] = MAIL;
        }
        r[0x12..0x14].copy_from_slice(&self.gold.to_le_bytes());
        for (i, g) in self.goods.iter().enumerate() {
            own_count(&mut r[0x17..0x25], GOODS + i as u8, g.count);
        }
        r
    }
}

/// Sets the possession bit of thing `n` (33..=80) in a 37-byte record:
/// eight to a byte from byte 0x1F, high bit first, as the decoder reads
/// them.
pub fn own(r: &mut [u8; 37], n: u8) {
    assert!((33..=80).contains(&n), "thing {n} can't be owned");
    let i = n as usize - 33;
    r[0x17 + 8 + i / 8] |= 0x80 >> (i % 8);
}

impl Player {
    /// Whether this individual has `kit` at all.
    pub fn has(&self, kit: Kit) -> bool {
        self.gear.owned().contains(&kit)
    }
}

/// The box (width, height in screen pixels) of resident 0, 1, ..
/// pictures, `RESIDENT_INSET` pixels in from the square's top-left corner
/// and short of its other edges, so it never touches a neighbour's; past
/// the list they are solid 16 x 16.
pub const RESIDENT_BOXES: [(usize, usize); 6] = [(4, 12), (12, 4), (4, 4), (8, 12), (12, 8), (8, 8)];
pub const RESIDENT_INSET: usize = 2;

/// A creature of ours living in the scenario's room (a resident slot of
/// region 1), for the creature captures (docs/capture.md 10.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resident {
    /// Name and stats, as for a player (`name` up to 10 letters).
    pub stats: Player,
    /// Its room square, counted from the room's top-left wall square.
    pub at: (u8, u8),
    /// 0 thief, 1 neutral, 2 enemy, 3 friend (as the decoder reads them).
    pub alignment: u8,
    pub aggressive: bool,
    pub brave: bool,
    /// The Mimics choice: bit 7 of record byte 0x09 (format notes).
    pub mimic: bool,
    /// Its room in region 1 (0 the test room, 1 the side room).
    pub room: u8,
    /// Gold carried (the wealth count).
    pub wealth: u16,
    /// Treasures of ours it owns, by weight (things `CARRY`.., numbered
    /// across all residents in slot order).
    pub carry: Vec<u16>,
    /// It owns and holds our melee weapon (thing `BLADE`) of this power
    /// (the kit keys, `Player::with`, give the rest).
    pub sword: Option<u8>,
}

impl Resident {
    /// `key=value` pairs separated by commas: `x`, `y`, `align` (thief,
    /// neutral, enemy, friend), `aggressive`, `brave` and `mimic` (0 or 1), `room`
    /// (0 or 1), `gold` (wealth), `carry` (treasure weights joined by `+`),
    /// `sword` (the power of our melee weapon, owned and held),
    /// and any stat `Player::with` takes. Default: a Speed 3 peaceful, cautious
    /// friend named A with Constitution and Life Force 10.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut r = Resident {
            stats: Player::default().with("name=A,spd=3,con=10,lf=10")?,
            at: (8, 2),
            alignment: 3,
            aggressive: false,
            brave: false,
            mimic: false,
            room: 0,
            wealth: 0,
            carry: Vec::new(),
            sword: None,
        };
        let mut rest = Vec::new();
        for kv in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').ok_or(format!("{kv}: want key=value"))?;
            let flag = || match v {
                "0" => Ok(false),
                "1" => Ok(true),
                _ => Err(format!("{kv}: 0 or 1")),
            };
            let num = || v.parse::<u8>().map_err(|_| format!("{kv}: bad number"));
            match k {
                "x" => r.at.0 = num()?,
                "y" => r.at.1 = num()?,
                "align" => {
                    r.alignment = match v {
                        "thief" => 0,
                        "neutral" => 1,
                        "enemy" => 2,
                        "friend" => 3,
                        _ => return Err(format!("{kv}: thief, neutral, enemy or friend")),
                    }
                }
                "aggressive" => r.aggressive = flag()?,
                "brave" => r.brave = flag()?,
                "mimic" => r.mimic = flag()?,
                "room" => r.room = num()?,
                "sword" => r.sword = Some(num()?.min(31)),
                "gold" => r.wealth = v.parse().map_err(|_| format!("{kv}: bad number"))?,
                "carry" => {
                    r.carry = v
                        .split('+')
                        .map(|w| w.parse::<u16>().map_err(|_| format!("{kv}: bad weight")))
                        .collect::<Result<_, _>>()?
                }
                _ => rest.push(kv),
            }
        }
        r.stats = r.stats.with(&rest.join(","))?;
        if r.sword.is_some() {
            r.stats.gear.hold = Some(Kit::Blade);
        }
        Ok(r)
    }

    /// The resident record: the player record's stats on its square, the
    /// strategy in byte 4 with the Speed, its room of region 1, picture
    /// `picture` (64..109, all solid in our scenarios), its gold, and
    /// things `first_carry`.. for its `carry` list.
    pub fn record(&self, picture: u8, first_carry: u8) -> [u8; 37] {
        let mut r = self.stats.record(self.at);
        r[0x01] = self.stats.strength;
        r[0x04] = self.stats.speed
            | self.alignment << 4
            | u8::from(self.aggressive) << 6
            | u8::from(self.brave) << 7;
        r[0x10] = 1 << 4 | (self.room & 0x0F);
        r[0x12..0x14].copy_from_slice(&self.wealth.to_le_bytes());
        r[0x16] = picture + 2;
        if self.mimic {
            r[0x09] |= 0x80;
        }
        for k in 0..self.carry.len() {
            own(&mut r, first_carry + k as u8);
        }
        r
    }
}

/// The map cell the player starts on, and the open field around it.
pub struct MoveBasic {
    pub start: (u8, u8),
    /// Inclusive bounds of the open field; the ring around it is wall.
    pub field: (u8, u8, u8, u8),
    /// An open marker cell inside the field (terrain 2, a 16 x 16 box).
    pub marker: (u8, u8),
    /// A second marker (terrain 3, a 16 x 8 box), so one stays in view
    /// along a walk east of more than 12 squares.
    pub marker2: (u8, u8),
    /// A third marker (terrain 4, an 8 x 16 box), in view near the west
    /// wall.
    pub marker3: (u8, u8),
    /// A map door (terrain 12, door 0) into region 1, room 0.
    pub door: (u8, u8),
    /// Where the door leads: a square of that room, counted from its
    /// top-left wall square.
    pub room_entry: (u8, u8),
    /// A retired player of our own, offered at start-up.
    pub player: Option<Player>,
    /// An obstacle (thing `OBSTACLE`, type 10) on this room square.
    pub obstacle: Option<(u8, u8)>,
    /// Treasures of these weights (things `FIRST_WEIGHT`..), in a row east
    /// of the room's entry square, one a square.
    pub weights: Vec<u16>,
    /// Magic spells of ours (things `SPELL`, `SPELL` - 1, ..); the retired
    /// player owns them.
    pub spells: Vec<Spell>,
    /// A magic item of ours (thing `ITEM`) that acts when used, with this
    /// action and parameter; the retired player owns it.
    pub item: Option<(u8, u8)>,
    /// A second retired player of ours, in the second slot.
    pub player2: Option<Player>,
    /// Treasures (things `TAKE`, `TAKE` + 1, ..) on these room squares, of
    /// weight 1 unless `take_weights` gives their first two property bytes.
    pub takes: Vec<(u8, u8)>,
    pub take_weights: Vec<(u8, u8)>,
    /// The `takes` show no message when taken (the `loose` ones keep the
    /// template's, which the runs answer).
    pub quiet_takes: bool,
    /// A one-way portal (thing `EXIT`) on this room square, to world map
    /// point 32 at the second cell (door table entry 1).
    pub exit: Option<((u8, u8), (u8, u8))>,
    /// A portal open only to owners of the key (thing `LOCK`, door table
    /// entry 2).
    pub lock: Option<Lock>,
    /// Creatures of ours in the room, resident slots 0, 1, ..
    pub residents: Vec<Resident>,
    /// A second room (room 1, 10 x 8, SIDE ROOM) and a one-way portal
    /// (thing `SIDE`, door table entry 3) on this room 0 square leading to
    /// the second square, in room 1.
    pub side: Option<((u8, u8), (u8, u8))>,
    /// What the side portal is (docs/capture.md 10.29).
    pub side_door: SideDoor,
    /// The region's random creature 0 (picture 70, `RESIDENT_BOXES[5]`)
    /// and room 0's chance for it, 0..15 (5% each).
    pub random_creature: Option<Resident>,
    pub room_chance: u8,
    /// The side room's chance for random creature 0.
    pub side_chance: u8,
    /// Piles of gold (thing `GOLD`) on room 0 squares: x, y, amount.
    pub gold: Vec<(u8, u8, u16)>,
    /// The stats of our blade, bow and mail, over `KitSpec::default_for`
    /// (the blade's power from the first `sword=` otherwise). Each is
    /// written when given or when anyone has it.
    pub blade: Option<KitSpec>,
    pub bow: Option<KitSpec>,
    pub mail: Option<KitSpec>,
    /// The region's store (thing `STORE`) on this room 0 square.
    pub store: Option<(u8, u8)>,
    /// The region's stock: treasures of ours (things `STOCK`..) of these
    /// values and counts.
    pub stock: Vec<Ware>,
    /// The world map's random creatures, slots 0, 1, .. (at most 8;
    /// pictures `MAP_CREATURE_PICTURE`..).
    pub map_creatures: Vec<MapCreature>,
    /// A patch of terrain `PATCH_TERRAIN` (GRASS, open, a sparse dot
    /// picture) over these inclusive map bounds, inside the field; the
    /// markers and the door stay on top.
    pub patch: Option<(u8, u8, u8, u8)>,
    /// Encounter area item lists of ours (docs/capture.md 10.26): area n
    /// (1..4) and its items (x, y, thing, parameter), in place of the
    /// template's list at world map block + `AREA_LISTS`.
    pub area_lists: Vec<AreaList>,
    /// Fixed things of other types on room 0 squares (`room_things`).
    pub room_things: Vec<RoomThing>,
    /// Things of ours byte for byte, on top of the rest (`Put`).
    pub puts: Vec<Put>,
    /// Master creatures of ours (`master`).
    pub masters: Vec<(u8, Resident)>,
}

/// Where the world map block's five room item lists start (room 0 the
/// open map, rooms 1..4 the encounter areas), in the room list format: a
/// u16 length counting itself, then 3-byte items. A format find from the
/// corpus, checked in docs/capture.md 10.26.
pub const AREA_LISTS: usize = 0x810;
/// An area (1..4) and its items: x, y, thing, parameter.
pub type AreaList = (u8, Vec<(u8, u8, u8, u8)>);
/// Things an area list may name that `area_lists` defines: treasures of
/// weight 1 and value 1 (`AREA_THING`..=`AREA_THING_LAST`, the half
/// marker picture) and the store (`STORE`).
pub const AREA_THING: u8 = 42;
pub const AREA_THING_LAST: u8 = 49;

/// Rewrites the map block's room item lists with `lists` in place of the
/// template's, and defines the things of ours they name.
fn area_lists(f: &mut Fixture, lists: &[AreaList]) {
    if lists.is_empty() {
        return;
    }
    let base = f.l.world_map + AREA_LISTS;
    let mut rooms: Vec<Vec<u8>> = Vec::new();
    let mut at = base;
    for _ in 0..5 {
        // No template (the tests): zeros, taken as empty lists.
        let n = u16::from_le_bytes([f.data[at], f.data[at + 1]]) as usize;
        assert!(n <= 0x200, "template map list length {n}");
        rooms.push(f.data[(at + 2).min(at + n)..at + n].to_vec());
        at += n;
    }
    let old_end = at;
    for (area, items) in lists {
        assert!((1..=4).contains(area), "areas are 1..4");
        rooms[*area as usize] = items
            .iter()
            .flat_map(|&(x, y, t, p)| [x << 4 | y, t, p])
            .collect();
        for &(_, _, t, _) in items {
            if (AREA_THING..=AREA_THING_LAST).contains(&t) {
                f.thing(
                    t as usize,
                    &format!("AREATHING{}", char::from(b'A' + t - AREA_THING)),
                    [0x01, 1, 1, PIC_MARKER2 as u8],
                );
                no_messages(f, t as usize);
            } else if t == STORE {
                f.thing(STORE as usize, "STORE", [0x0C, PIC_MARKER as u8, 0, 0]);
            }
        }
    }
    let mut out = Vec::new();
    for r in &rooms {
        out.extend_from_slice(&((r.len() + 2) as u16).to_le_bytes());
        out.extend_from_slice(r);
    }
    assert!(base + out.len() <= f.l.world_map + 0xC00, "map lists overflow");
    let end = old_end.max(base + out.len());
    f.data[base..end].fill(0);
    f.data[base..base + out.len()].copy_from_slice(&out);
}

/// A random creature of the world map: who it is, the terrain it appears
/// in and its chance code (the low nibble the decoder reads: 0..4 give 0
/// to 8 % in steps of 2, 5..15 give 10 to 60 % in steps of 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapCreature {
    pub creature: Resident,
    pub terrain: u8,
    pub chance: u8,
}

impl MapCreature {
    /// The `Resident::parse` keys plus `terrain` (0..15, default 0, the
    /// field) and `chance` (the code, 0..15, default 15: 60 %).
    pub fn parse(spec: &str) -> Result<Self, String> {
        let (mut terrain, mut chance) = (0u8, 15u8);
        let mut rest = Vec::new();
        for kv in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let num = |v: &str| v.parse::<u8>().map_err(|_| format!("{kv}: bad number"));
            match kv.split_once('=') {
                Some(("terrain", v)) => terrain = num(v)?.min(15),
                Some(("chance", v)) => chance = num(v)?.min(15),
                _ => rest.push(kv),
            }
        }
        Ok(MapCreature {
            creature: Resident::parse(&rest.join(","))?,
            terrain,
            chance,
        })
    }
}

/// The encounter patch's terrain and picture, and map creature 0's
/// picture (a 12 x 12 box; the next ones solid).
pub const PATCH_TERRAIN: u8 = 5;
pub const PIC_PATCH: usize = 6;
pub const MAP_CREATURE_PICTURE: u8 = 71;
pub const MAP_CREATURE_BOX: (usize, usize) = (12, 12);

/// A locked one-way room door of ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lock {
    /// The portal's room square.
    pub at: (u8, u8),
    /// Where it leads, in the same room.
    pub to: (u8, u8),
    /// "Destroy needed thing": passing takes the key.
    pub destroy: bool,
    /// Whether the retired player owns the key (thing `KEY`).
    pub key_owned: bool,
}

/// The first master thing slot of the `takes` treasures.
pub const TAKE: u8 = 60;
/// The key, a treasure (carriable: 1-80).
pub const KEY: u8 = 69;
/// The exit portal and the locked portal.
pub const EXIT: u8 = 101;
pub const LOCK: u8 = 102;
/// The portal into the side room.
pub const SIDE: u8 = 103;

/// One spell of ours: its cost and what it does (action code, parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spell {
    pub cost: u8,
    pub action: u8,
    pub param: u8,
}

/// Action code 10: display long message.
pub const LONG_MESSAGE: u8 = 10;

impl Spell {
    /// `COST` (shows long message 1) or `COST:ACTION:PARAM`.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let n: Vec<&str> = spec.split(':').collect();
        let num = |t: &str| -> Result<u8, String> {
            let t = t.trim();
            let v = if let Some(h) = t.strip_prefix("0x") {
                u8::from_str_radix(h, 16)
            } else {
                t.parse()
            };
            v.map_err(|_| format!("{spec}: bad number {t}"))
        };
        match n.as_slice() {
            [c] => Ok(Spell {
                cost: num(c)?,
                action: LONG_MESSAGE,
                param: 1,
            }),
            [c, a, p] => Ok(Spell {
                cost: num(c)?,
                action: num(a)?,
                param: num(p)?,
            }),
            _ => Err(format!("{spec}: want COST or COST:ACTION:PARAM")),
        }
    }
}

/// The master thing slot of our first spell (1-80, so a player can own it);
/// further spells take the slots below it.
pub const SPELL: u8 = 80;
/// Long message 1, shown when the spell works.
pub const SPELL_MESSAGE: &str = "THE SPELL WORKED";
/// The master thing slot of our magic item, below the weight row.
pub const ITEM: u8 = 70;
/// Long message 2, for an item that displays a message.
pub const ITEM_MESSAGE: &str = "THE ITEM WORKED";

/// A fixed thing of ours on a room 0 square: its type code (8 space, 9
/// custom space, 11 custom obstacle; `--store` places a store) and the
/// square.
pub type RoomThing = (u8, u8, u8);

/// The master slots `room_things` takes, one per type code 8, 9, 11.
pub const ROOM_THING: [(u8, u8, &str); 3] = [(8, 104, "SPACE"), (9, 105, "CSPACE"), (11, 106, "COBST")];

/// Parses `KIND:X,Y` (`space`, `custom-space`, `custom-obstacle`).
pub fn room_thing(spec: &str) -> Result<RoomThing, String> {
    let (kind, at) = spec.split_once(':').ok_or(format!("{spec}: want KIND:X,Y"))?;
    let code = match kind {
        "space" => 8,
        "custom-space" => 9,
        "custom-obstacle" => 11,
        _ => return Err(format!("{kind}: space, custom-space or custom-obstacle")),
    };
    let (x, y) = at.split_once(',').ok_or(format!("{spec}: want KIND:X,Y"))?;
    let n = |v: &str| v.trim().parse::<u8>().map_err(|_| format!("{spec}: bad square"));
    Ok((code, n(x)?, n(y)?))
}

/// Writes `room_things`' things (the door picture, open to anyone, no
/// action worth naming: a custom space triggers when a thing is dropped
/// on it, parameter 0) and places them, to see which squares refuse a
/// creature's drop (docs/capture.md 10.32).
fn room_things(f: &mut Fixture, things: &[RoomThing], items: &mut Vec<(u8, u8, u8, u8)>) {
    for &(code, x, y) in things {
        let &(_, slot, name) = ROOM_THING.iter().find(|t| t.0 == code).expect("type code");
        f.thing(slot as usize, name, [code, PIC_DOOR as u8, 0, 0]);
        no_messages(f, slot as usize);
        items.push((x, y, slot, 0));
    }
}

/// A thing of ours written byte for byte (docs/capture.md 10.40): a master
/// slot, optionally its four property bytes (name `PUT..`, messages
/// cleared; `PUT` and two letters), and the squares it lies on, room 0's or (`s`) the side
/// room's, each with its placement parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Put {
    pub slot: u8,
    pub props: Option<[u8; 4]>,
    /// (room, x, y, parameter)
    pub at: Vec<(u8, u8, u8, u8)>,
}

impl Put {
    /// `SLOT[=HEX8][@SQ/SQ..]`, a square `[s]X,Y[,P]` (P default 0):
    /// `104=48460E3C@6,4` writes thing 104 as 48 46 0E 3C and puts it on
    /// 6,4; `81@9,4,35/15,14,0` places thing 81 twice without defining it.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let (head, squares) = match spec.split_once('@') {
            Some((h, s)) => (h, s),
            None => (spec, ""),
        };
        let (slot, hex) = match head.split_once('=') {
            Some((s, h)) => (s, Some(h)),
            None => (head, None),
        };
        let slot: u8 = slot.trim().parse().map_err(|_| format!("{spec}: bad slot"))?;
        if !(1..=127).contains(&slot) {
            return Err(format!("{spec}: slot 1..127"));
        }
        let props = match hex.map(str::trim) {
            Some(h) if h.len() == 8 => {
                let mut b = [0u8; 4];
                for (i, x) in b.iter_mut().enumerate() {
                    *x = u8::from_str_radix(&h[2 * i..2 * i + 2], 16)
                        .map_err(|_| format!("{spec}: bad hex"))?;
                }
                Some(b)
            }
            Some(_) => return Err(format!("{spec}: want 8 hex digits")),
            None => None,
        };
        let mut at = Vec::new();
        for sq in squares.split('/').map(str::trim).filter(|s| !s.is_empty()) {
            let (room, sq) = match sq.strip_prefix('s') {
                Some(r) => (1, r),
                None => (0, sq),
            };
            let v: Vec<u8> = sq
                .split(',')
                .map(|n| {
                    n.trim()
                        .parse::<u8>()
                        .map_err(|_| format!("{spec}: bad square {sq}"))
                })
                .collect::<Result<_, _>>()?;
            match v.as_slice() {
                [x, y] => at.push((room, *x, *y, 0)),
                [x, y, p] => at.push((room, *x, *y, *p)),
                _ => return Err(format!("{spec}: a square is X,Y or X,Y,P")),
            }
        }
        Ok(Put { slot, props, at })
    }
}

/// Writes the puts' things and returns their placements, room by room, in
/// the order given (put first, so on top of the room's other things).
fn puts(f: &mut Fixture, puts: &[Put]) -> [Vec<(u8, u8, u8, u8)>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for p in puts {
        if let Some(b) = p.props {
            // Lettered (PUTAA, PUTEA, ..): names pack few digits.
            let l = |n: u8| char::from(b'A' + n % 26);
            f.thing(p.slot as usize, &format!("PUT{}{}", l(p.slot / 26), l(p.slot)), b);
            no_messages(f, p.slot as usize);
        }
        for &(room, x, y, param) in &p.at {
            out[room as usize].push((x, y, p.slot, param));
        }
    }
    out
}

/// A master creature of ours (docs/capture.md 10.40), for summons:
/// `N:SPEC`, master creature N (1..128) as a `Resident` (its square and
/// room unused), picture 74 (solid), the template's class kept.
pub fn master(spec: &str) -> Result<(u8, Resident), String> {
    let (n, rest) = spec.split_once(':').ok_or_else(|| format!("{spec}: N:SPEC"))?;
    let n: u8 = n.trim().parse().map_err(|_| format!("{spec}: bad number"))?;
    if !(1..=128).contains(&n) {
        return Err(format!("{spec}: master creature 1..128"));
    }
    Ok((n, Resident::parse(rest)?))
}

/// Sets our magic item's "disappears after use" bit (bit 4 of thing
/// `ITEM`'s first property byte) on a written scenario disk, to watch a
/// used-up item and a store's stock (docs/capture.md 10.31).
pub fn item_once(img: &mut Image) {
    let at = acs_core::layout::C64.things + acs_core::layout::things::PROPS + (ITEM as usize - 1) * 4;
    img.data[at] |= 0x10;
}

/// Sets when our magic item acts (docs/capture.md 10.42): `spec` is
/// `use`, `pickup` and `drop` joined by `+`. Its extended record (record 0
/// of the magic part) holds them: byte 0 bit 7 when used, byte 1 bit 7
/// when picked up, bit 6 when dropped; the action, picture and parameter
/// are kept.
pub fn item_when(img: &mut Image, spec: &str) -> Result<(), String> {
    use acs_core::layout::{things, C64};
    let (mut used, mut picked, mut dropped) = (false, false, false);
    for w in spec.split('+').map(str::trim) {
        match w {
            "use" => used = true,
            "pickup" => picked = true,
            "drop" => dropped = true,
            _ => return Err(format!("{w}: use, pickup or drop")),
        }
    }
    let at = C64.things + things::EXTENDED + img.data[C64.things + things::MAGIC_ITEM_OFFSET] as usize;
    img.data[at] = (img.data[at] & 0x7F) | if used { 0x80 } else { 0 };
    img.data[at + 1] =
        (img.data[at + 1] & 0x3F) | if picked { 0x80 } else { 0 } | if dropped { 0x40 } else { 0 };
    Ok(())
}

/// Sets a thing's "ACS may add" count (docs/capture.md 10.38): `spec` is
/// `THING:N`, thing 1..128, N 0..15, the high nibble of the thing block's
/// byte at + 0x800 + (thing - 1); the low nibble is kept.
pub fn may_add(img: &mut Image, spec: &str) -> Result<(), String> {
    let (t, n) = spec.split_once(':').ok_or_else(|| format!("{spec}: THING:N"))?;
    let t: usize = t.trim().parse().map_err(|_| format!("{spec}: bad thing"))?;
    let n: u8 = n.trim().parse().map_err(|_| format!("{spec}: bad count"))?;
    if !(1..=acs_core::layout::things::COUNT).contains(&t) || n > 15 {
        return Err(format!("{spec}: thing 1..128, count 0..15"));
    }
    let at = acs_core::layout::C64.things + acs_core::layout::things::ACS_ADDS + t - 1;
    img.data[at] = (img.data[at] & 0x0F) | (n << 4);
    Ok(())
}

/// Writes long message N of ours (docs/capture.md 10.45): `spec` is
/// `N:TEXT`, the text stored as is (the eight lines of 32 characters run
/// on, padded with spaces to 256).
pub fn long_message(img: &mut Image, spec: &str) -> Result<(), String> {
    use acs_core::layout::{C64, LONG_MESSAGE_COUNT, LONG_MESSAGE_LEN};
    let (n, text) = spec.split_once(':').ok_or_else(|| format!("{spec}: N:TEXT"))?;
    let n: usize = n.trim().parse().map_err(|_| format!("{spec}: bad number"))?;
    if !(1..=LONG_MESSAGE_COUNT).contains(&n) {
        return Err(format!("{spec}: message 1..{LONG_MESSAGE_COUNT}"));
    }
    let b = acs_core::text::encode_ascii(text, LONG_MESSAGE_LEN)
        .ok_or_else(|| format!("{spec}: text not ASCII or over {LONG_MESSAGE_LEN}"))?;
    let at = C64.long_message(n - 1);
    img.data[at..at + LONG_MESSAGE_LEN].copy_from_slice(&b);
    Ok(())
}

/// Writes bytes into the world map block (docs/capture.md 10.34): `spec`
/// is `OFF:HEX..`, the offset from the block's start and the bytes, both
/// in hex (`806:0042` puts 00 42 at + 0x806).
pub fn map_bytes(img: &mut Image, spec: &str) -> Result<(), String> {
    let (off, hex) = spec.split_once(':').ok_or_else(|| format!("{spec}: OFF:HEX"))?;
    let off = usize::from_str_radix(off.trim(), 16).map_err(|_| format!("{spec}: bad offset"))?;
    let hex = hex.trim();
    if hex.is_empty() || hex.len() % 2 != 0 || off + hex.len() / 2 > 0xC00 {
        return Err(format!("{spec}: bytes must be whole hex pairs inside the block"));
    }
    let at = acs_core::layout::C64.world_map + off;
    for (i, pair) in hex.as_bytes().chunks(2).enumerate() {
        let pair = std::str::from_utf8(pair).map_err(|_| format!("{spec}: bad hex"))?;
        img.data[at + i] = u8::from_str_radix(pair, 16).map_err(|_| format!("{spec}: bad hex"))?;
    }
    Ok(())
}

/// The first master thing slot of the weight row (carriable things must be
/// 1-80: possessions are a bitmap over them).
pub const FIRST_WEIGHT: u8 = 71;

/// A treasure's first two property bytes for a weight: x1 up to 255, else
/// x20 (bit 6) for multiples of 20 up to 5,100.
pub fn weight_bytes(w: u16) -> Result<(u8, u8), String> {
    if w <= 255 {
        Ok((0x01, w as u8))
    } else if w % 20 == 0 && w / 20 <= 255 {
        Ok((0x01 | 0x40, (w / 20) as u8))
    } else {
        Err(format!(
            "weight {w}: above 255 it must be a multiple of 20, at most 5,100"
        ))
    }
}

/// A take weight: `N` (as `weight_bytes`) or `x20:N`, stored as N / 20
/// with the x20 bit even when N fits in a byte.
pub fn take_weight(spec: &str) -> Result<(u8, u8), String> {
    match spec.strip_prefix("x20:") {
        Some(n) => {
            let w: u16 = n.parse().map_err(|_| format!("{spec}: bad weight"))?;
            if w % 20 != 0 || w / 20 > 255 {
                return Err(format!("{spec}: a multiple of 20, at most 5,100"));
            }
            Ok((0x01 | 0x40, (w / 20) as u8))
        }
        None => weight_bytes(spec.parse().map_err(|_| format!("{spec}: bad weight"))?),
    }
}

/// The first master thing slot of the treasures residents carry (up to
/// `TAKE`).
pub const CARRY: u8 = 50;
/// Our melee weapon, which `sword=` creatures own and hold.
pub const BLADE: u8 = 59;
/// Its extended record (weapons' records start at offset 0).
pub const BLADE_RECORD: u8 = 0;
/// Our missile weapon and our armor, and their extended records.
pub const BOW: u8 = 41;
pub const BOW_RECORD: u8 = 1;
pub const MAIL: u8 = 40;
pub const MAIL_RECORD: u8 = 2;
/// Gold: thing 81 in every corpus adventure (docs/format-notes.md).
pub const GOLD: u8 = 81;

/// The master thing slot our obstacle takes (over the builder set's).
pub const OBSTACLE: u8 = 100;

impl Default for MoveBasic {
    fn default() -> Self {
        MoveBasic {
            start: (12, 12),
            field: (6, 6, 34, 18),
            marker: (15, 14),
            marker2: (27, 14),
            marker3: (9, 14),
            door: (12, 16),
            room_entry: (4, 4),
            player: None,
            obstacle: None,
            weights: Vec::new(),
            spells: Vec::new(),
            item: None,
            player2: None,
            takes: Vec::new(),
            take_weights: Vec::new(),
            quiet_takes: false,
            exit: None,
            lock: None,
            residents: Vec::new(),
            side: None,
            side_door: SideDoor::OneWay,
            random_creature: None,
            room_chance: 0,
            side_chance: 0,
            gold: Vec::new(),
            store: None,
            stock: Vec::new(),
            blade: None,
            bow: None,
            mail: None,
            map_creatures: Vec::new(),
            patch: None,
            area_lists: Vec::new(),
            room_things: Vec::new(),
            puts: Vec::new(),
            masters: Vec::new(),
        }
    }
}

impl MoveBasic {
    /// The `loose` scenario (docs/capture.md 10.8): a Speed 6 player of
    /// ours with Wisdom 20 (and `player` over that) owning the item, two
    /// things to take west of the room's entry, a door out to the map
    /// south of it and a locked door north of it.
    pub fn loose(player: &str, key: bool, destroy: bool) -> Result<Self, String> {
        Ok(MoveBasic {
            player: Some(Player::default().with("spd=6,wis=20")?.with(player)?),
            item: Some((LONG_MESSAGE, 2)),
            takes: vec![(3, 4), (2, 4)],
            exit: Some(((4, 5), (20, 12))),
            lock: Some(Lock {
                at: (4, 3),
                to: (6, 7),
                destroy,
                key_owned: key,
            }),
            ..MoveBasic::default()
        })
    }

    /// Refuses a combination `move_basic` can't write as asked: two of our
    /// things in one master thing slot (spells count down from 80, the
    /// weight row up from 71, the takes from 60, ..), more than a range
    /// holds, residents past the six box shapes the observer tells apart
    /// (or sharing picture 70 with the random creature), or two players
    /// with different goods (things 13.. are written once, for both).
    /// `move_basic` itself is unchanged for every scenario this passes.
    pub fn check(&self) -> Result<(), String> {
        let mut slots: std::collections::BTreeMap<u8, String> = Default::default();
        let mut take = |n: usize, what: String| -> Result<(), String> {
            let slot = u8::try_from(n)
                .ok()
                .filter(|n| (1..=127).contains(n))
                .ok_or(format!("{what}: thing {n} is past the master things (1..127)"))?;
            match slots.get(&slot) {
                Some(other) if *other != what => {
                    Err(format!("thing {slot} would be both {other} and {what}"))
                }
                _ => {
                    slots.insert(slot, what);
                    Ok(())
                }
            }
        };
        // Spells: owned by the player, so 33..=80 (48 at most).
        if self.spells.len() > SPELL as usize - 32 {
            return Err(format!(
                "{} spells: at most {} (things {SPELL} down to 33, which a player can own)",
                self.spells.len(),
                SPELL - 32
            ));
        }
        for i in 0..self.spells.len() {
            take(SPELL as usize - i, format!("spell {}", i + 1))?;
        }
        if self.item.is_some() {
            take(ITEM as usize, "the magic item".into())?;
        }
        if self.lock.is_some() {
            take(KEY as usize, "the key".into())?;
            take(LOCK as usize, "the locked door".into())?;
        }
        if self.exit.is_some() {
            take(EXIT as usize, "the exit".into())?;
        }
        if self.side.is_some() {
            take(SIDE as usize, "the side portal".into())?;
        }
        if self.obstacle.is_some() {
            take(OBSTACLE as usize, "the obstacle".into())?;
        }
        for (i, &w) in self.weights.iter().enumerate() {
            weight_bytes(w)?;
            take(FIRST_WEIGHT as usize + i, format!("weight {}", i + 1))?;
        }
        for i in 0..self.takes.len() {
            take(TAKE as usize + i, format!("take {}", i + 1))?;
        }
        let wealthy = self
            .residents
            .iter()
            .chain(self.random_creature.iter())
            .any(|c| c.wealth > 0);
        if !self.gold.is_empty() || wealthy {
            take(GOLD as usize, "the gold".into())?;
        }
        // The kit, written when given or when anyone has it.
        let individuals: Vec<&Player> = self
            .player
            .iter()
            .chain(self.player2.iter())
            .chain(self.residents.iter().map(|c| &c.stats))
            .chain(self.random_creature.iter().map(|c| &c.stats))
            .chain(self.map_creatures.iter().map(|m| &m.creature.stats))
            .collect();
        for (kit, given, name) in [
            (Kit::Blade, self.blade, "the blade"),
            (Kit::Bow, self.bow, "the bow"),
            (Kit::Mail, self.mail, "the mail"),
        ] {
            if given.is_some() || individuals.iter().any(|p| p.has(kit)) {
                take(kit.thing() as usize, name.into())?;
            }
        }
        if self.store.is_some() {
            take(STORE as usize, "the store".into())?;
        }
        for (first, name, wares) in [(STOCK, "ware", &self.stock), (GOODS, "good", &self.goods()?)] {
            if wares.len() > 12 {
                return Err(format!("{} {name}s: at most 12", wares.len()));
            }
            for (i, w) in wares.iter().enumerate() {
                value_bytes(w.value)?;
                take(first as usize + i, format!("{name} {}", i + 1))?;
            }
        }
        let carried: usize = self
            .residents
            .iter()
            .chain(self.random_creature.iter())
            .map(|c| c.carry.len())
            .sum();
        if carried > (BLADE - CARRY) as usize {
            return Err(format!(
                "{carried} carried treasures: at most {} (things {CARRY}..{})",
                BLADE - CARRY,
                BLADE - 1
            ));
        }
        for i in 0..carried {
            take(CARRY as usize + i, format!("carried treasure {}", i + 1))?;
        }
        for &(code, _, _) in &self.room_things {
            if let Some(&(_, slot, name)) = ROOM_THING.iter().find(|t| t.0 == code) {
                take(slot as usize, format!("room thing {name}"))?;
            }
        }
        for (area, items) in &self.area_lists {
            if !(1..=4).contains(area) {
                return Err(format!("area list {area}: areas are 1..4"));
            }
            for &(_, _, t, _) in items {
                if (AREA_THING..=AREA_THING_LAST).contains(&t) {
                    take(t as usize, format!("area thing {t}"))?;
                } else if t == STORE {
                    take(STORE as usize, "the store".into())?;
                }
            }
        }
        // Pictures: residents 65.. with `RESIDENT_BOXES`' shapes, the random
        // creature 70 (resident 5's), map creatures 71.., masters 74.
        if self.residents.len() > RESIDENT_BOXES.len() {
            return Err(format!(
                "{} residents: at most {} (one box shape each, pictures 65..70)",
                self.residents.len(),
                RESIDENT_BOXES.len()
            ));
        }
        if self.random_creature.is_some() && self.residents.len() == RESIDENT_BOXES.len() {
            return Err("resident 6 and the random creature would share picture 70".into());
        }
        if self.map_creatures.len() > wm::CREATURE_COUNT {
            return Err(format!(
                "{} map creatures: at most {}",
                self.map_creatures.len(),
                wm::CREATURE_COUNT
            ));
        }
        if self.map_creatures.iter().any(|m| !m.creature.carry.is_empty()) {
            return Err("map creatures carry nothing of ours".into());
        }
        let master_picture = 74usize;
        if !self.masters.is_empty()
            && self.map_creatures.len() > master_picture - MAP_CREATURE_PICTURE as usize
        {
            return Err(format!(
                "map creature {} and the master creatures would share picture {master_picture}",
                master_picture - MAP_CREATURE_PICTURE as usize + 1
            ));
        }
        Ok(())
    }

    /// The goods the players own (things `GOODS`..): the same list for
    /// both when both have some.
    fn goods(&self) -> Result<Vec<Ware>, String> {
        let mut lists = self
            .player
            .iter()
            .chain(self.player2.iter())
            .map(|p| &p.goods)
            .filter(|g| !g.is_empty());
        let first = lists.next().cloned().unwrap_or_default();
        if lists.any(|g| *g != first) {
            return Err("the two players' goods differ: things 13.. are written once, for both".into());
        }
        Ok(first)
    }
}

fn picture(f: &mut Fixture, n: usize, rows: [u8; 16], right: [u8; 16]) {
    let base = f.l.pictures + n * 16;
    for r in 0..16 {
        let half = if r < 8 { 0 } else { 0x800 };
        let row = r % 8;
        f.data[base + half + row] = rows[r];
        f.data[base + half + 8 + row] = right[r];
    }
}

/// Clears a thing's two message references: the template's builder-set
/// thing in that slot may have had one, which the program would show.
fn no_messages(f: &mut Fixture, n: usize) {
    f.thing_message(n, 0, 0);
    f.thing_message(n, 1, 0);
}

/// Starts a scenario: from zeros, or from a copy of a blank adventure disk
/// made by the user's own copy of the original program ("make an adventure
/// disk"). The original refuses disks that lack what that step writes
/// outside the adventure blocks, so real runs need the template; it is read
/// at run time and never stored in the repository (docs/capture.md 1.4).
fn start(template: Option<&[u8]>) -> Fixture {
    let mut f = Fixture::new(Platform::C64);
    if let Some(t) = template {
        assert_eq!(t.len(), f.data.len(), "template must be a 35-track .d64");
        f.data = t.to_vec();
    }
    f
}

/// `move-basic` (docs/capture.md section 7): one player on an open field of
/// the world map, walled in, nothing else.
pub fn move_basic(s: &MoveBasic, template: Option<&[u8]>) -> Image {
    let mut f = start(template);
    let l: &Layout = f.l;
    f.header("MOVE TEST", "HARNESS", "A FIELD TO WALK ON.");

    let p = l.palette;
    f.data[p..p + 4].copy_from_slice(&[PALETTE[0], PALETTE[1], PALETTE[2], 0x08 | PALETTE[3]]);

    // Every non-creature picture blank (the template holds builder-set art),
    // then the wall: colour 1 checks (01 pairs = 0x55, 0x00 rows between).
    for n in 0..64 {
        picture(&mut f, n, [0; 16], [0; 16]);
    }
    let wall: [u8; 16] = std::array::from_fn(|r| if r % 2 == 0 { 0x55 } else { 0x00 });
    picture(&mut f, PIC_WALL, wall, wall);
    picture(&mut f, PIC_MARKER, [0xAA; 16], [0xAA; 16]);
    picture(&mut f, PIC_DOOR, [0x55; 16], [0x55; 16]);
    let half: [u8; 16] = std::array::from_fn(|r| if r < 8 { 0xAA } else { 0x00 });
    picture(&mut f, PIC_MARKER2, half, half);
    picture(&mut f, PIC_MARKER3, [0xAA; 16], [0; 16]);
    // Room floors show master thing 127's picture: make it the blank one.
    let floor = l.things + acs_core::layout::things::PROPS + 126 * 4 + 1;
    f.data[floor] = (f.data[floor] & 0xC0) | PIC_FLOOR as u8;
    // Creature pictures 64..109: solid colour 3. Residents get 65.. with
    // their own box shapes (`RESIDENT_BOXES`), so the observer can tell
    // them from the players (64, 16 x 16) and from each other.
    for n in 64..110 {
        picture(&mut f, n, [0xFF; 16], [0xFF; 16]);
    }
    let boxes = RESIDENT_BOXES
        .iter()
        .enumerate()
        .map(|(i, &b)| (65 + i, b))
        .chain(std::iter::once((MAP_CREATURE_PICTURE as usize, MAP_CREATURE_BOX)));
    for (n, (w, h)) in boxes {
        // A byte is 4 double-width pixels: 8 screen pixels of one half,
        // the first in the top two bits. Colour 3 is bit pair 11.
        let (a, b) = (RESIDENT_INSET, RESIDENT_INSET + w);
        let byte = |half: usize| -> u8 {
            (0..4)
                .filter(|k| (a..b).contains(&(half * 8 + k * 2)))
                .fold(0, |m, k| m | 0b11 << (6 - 2 * k))
        };
        let on = |r: usize| (RESIDENT_INSET..RESIDENT_INSET + h).contains(&r);
        let rows: [u8; 16] = std::array::from_fn(|r| if on(r) { byte(0) } else { 0 });
        let right: [u8; 16] = std::array::from_fn(|r| if on(r) { byte(1) } else { 0 });
        picture(&mut f, n, rows, right);
    }
    // The patch: one colour-2 dot pixel every fourth row, left half only.
    let dots: [u8; 16] = std::array::from_fn(|r| if r % 4 == 1 { 0x20 } else { 0 });
    picture(&mut f, PIC_PATCH, dots, [0; 16]);

    let w = l.world_map;
    // Terrain 0: open field, blank picture. Terrain 1: impassable wall.
    f.put(w + wm::TERRAIN, &[0x40 | PIC_FLOOR as u8, 0]);
    f.put(w + wm::TERRAIN + 2, &[PIC_WALL as u8, 0]);
    f.put(w + wm::TERRAIN + 4, &[0x40 | PIC_MARKER as u8, 0]);
    f.put(w + wm::TERRAIN + 6, &[0x40 | PIC_MARKER2 as u8, 0]);
    f.put(w + wm::TERRAIN + 8, &[0x40 | PIC_MARKER3 as u8, 0]);
    // Terrain 12 (the first of the four door terrains), open.
    f.put(w + wm::TERRAIN + 24, &[0x40 | PIC_DOOR as u8, 0]);
    f.ascii(
        w + wm::TERRAIN_NAMES + 12 * wm::TERRAIN_NAME_LEN,
        "DOOR",
        wm::TERRAIN_NAME_LEN,
    );
    // Door 0 at s.door, leading to region 1, room 0, s.room_entry.
    f.put(w + wm::POINTS, &[s.door.0, s.door.1]);
    f.put(
        w + wm::DOOR_DESTINATIONS,
        &[1 << 4, s.room_entry.1 | s.room_entry.0 << 4],
    );
    f.ascii(w + wm::TERRAIN_NAMES, "FIELD", wm::TERRAIN_NAME_LEN);
    f.ascii(
        w + wm::TERRAIN_NAMES + wm::TERRAIN_NAME_LEN,
        "WALL",
        wm::TERRAIN_NAME_LEN,
    );
    f.ascii(
        w + wm::TERRAIN_NAMES + 2 * wm::TERRAIN_NAME_LEN,
        "MARKER",
        wm::TERRAIN_NAME_LEN,
    );
    let (x0, y0, x1, y1) = s.field;
    for y in 0..wm::SIZE {
        for x in 0..wm::SIZE {
            let (xu, yu) = (x as u8, y as u8);
            let inside = xu >= x0 && xu <= x1 && yu >= y0 && yu <= y1;
            let t = if (xu, yu) == s.marker {
                2u8
            } else if (xu, yu) == s.marker2 {
                3
            } else if (xu, yu) == s.marker3 {
                4
            } else if (xu, yu) == s.door {
                12
            } else if s
                .patch
                .is_some_and(|(px0, py0, px1, py1)| (px0..=px1).contains(&xu) && (py0..=py1).contains(&yu))
                && inside
            {
                PATCH_TERRAIN
            } else if inside {
                0
            } else {
                1
            };
            let a = w + wm::MAP + y * (wm::SIZE / 2) + x / 2;
            if x % 2 == 0 {
                f.data[a] = (f.data[a] & 0x0F) | t << 4;
            } else {
                f.data[a] = (f.data[a] & 0xF0) | t;
            }
        }
    }
    f.put(w + wm::START_X, &[s.start.0]);
    f.put(w + wm::START_Y, &[s.start.1]);
    f.ascii(
        w + wm::TERRAIN_NAMES + 3 * wm::TERRAIN_NAME_LEN,
        "MARKER 2",
        wm::TERRAIN_NAME_LEN,
    );
    f.ascii(
        w + wm::TERRAIN_NAMES + 4 * wm::TERRAIN_NAME_LEN,
        "MARKER 3",
        wm::TERRAIN_NAME_LEN,
    );
    if s.patch.is_some() {
        let t = PATCH_TERRAIN as usize;
        f.put(w + wm::TERRAIN + 2 * t, &[0x40 | PIC_PATCH as u8, 0]);
        f.ascii(
            w + wm::TERRAIN_NAMES + t * wm::TERRAIN_NAME_LEN,
            "GRASS",
            wm::TERRAIN_NAME_LEN,
        );
    }
    // The map's random creatures: record, chance code and terrain, name.
    // Not on any region (byte 0x10 = 0, as the master has it). The
    // template's slots are cleared first, so only ours can appear.
    assert!(
        s.map_creatures.len() <= wm::CREATURE_COUNT,
        "at most 8 map creatures"
    );
    for i in 0..wm::CREATURE_COUNT {
        f.put(w + wm::CREATURES + i * cr::RECORD_LEN, &[0; cr::RECORD_LEN]);
        f.put(w + wm::CREATURE_CHANCES + i, &[0]);
    }
    for (i, m) in s.map_creatures.iter().enumerate() {
        assert!(m.creature.carry.is_empty(), "map creatures carry nothing of ours");
        let mut r = m.creature.record(MAP_CREATURE_PICTURE + i as u8, CARRY);
        r[0x10] = 0;
        f.put(w + wm::CREATURES + i * cr::RECORD_LEN, &r);
        f.put(
            w + wm::CREATURE_CHANCES + i,
            &[m.terrain << 4 | (m.chance & 0x0F)],
        );
        f.packed(
            w + wm::CREATURE_NAMES + i * acs_core::layout::NAME_LEN,
            &m.creature.stats.name,
        );
    }
    for (i, sp) in s.spells.iter().enumerate() {
        // Type 6, cost, action, parameter.
        let n = SPELL as usize - i;
        f.thing(
            n,
            &format!("TESTSPELL{}", i + 1),
            [0x06, sp.cost, sp.action, sp.param],
        );
        no_messages(&mut f, n);
    }
    f.long_message(1, SPELL_MESSAGE);
    if let Some((action, param)) = s.item {
        // Type 2, weight 1, value 1, extended record 0 of the magic part
        // (the template's offset kept): action, acts when used (bit 7);
        // the door picture; the parameter.
        let off = f.data[l.things + acs_core::layout::things::MAGIC_ITEM_OFFSET];
        f.thing(ITEM as usize, "TESTITEM", [0x02, 1, 1, 0]);
        no_messages(&mut f, ITEM as usize);
        f.extended(Some(off), 0, [0x80 | (action & 0x0F), PIC_DOOR as u8, param]);
        f.long_message(2, ITEM_MESSAGE);
    }
    if let Some(p) = &s.player {
        let c = l.creatures;
        f.packed(c + cr::RETIRED_NAMES, &p.name);
        let mut r = p.record(s.start);
        // Possessions from byte 0x17: things 33-80 one bit each, eight to a
        // byte, high bit first (as the decoder reads them).
        let owned = (0..s.spells.len())
            .map(|i| SPELL as usize - i)
            .chain(s.item.map(|_| ITEM as usize))
            .chain(s.lock.filter(|k| k.key_owned).map(|_| KEY as usize));
        for n in owned {
            let i = n - 33;
            r[0x17 + 8 + i / 8] |= 0x80 >> (i % 8);
        }
        f.put(c + cr::RETIRED_RECORDS, &r);
    }
    if let Some(p) = &s.player2 {
        // The second slot, as the decoder reads it: the next name and the
        // next record. Owns nothing.
        let c = l.creatures;
        f.packed(c + cr::RETIRED_NAMES + 10, &p.name);
        f.put(c + cr::RETIRED_RECORDS + cr::RECORD_LEN, &p.record(s.start));
    }
    // The door table: entry 0 unused (as C64 adventures leave it), 1 the
    // exit to map point 32, 2 the locked door's square in this room.
    // 3 the side room's square.
    let mut portals = Vec::new();
    if s.exit.is_some() || s.lock.is_some() || s.side.is_some() {
        portals.push([0, 0]);
        portals.push([0, 0x20]);
        portals.push(s.lock.map_or([0, 0], |k| [1 << 4, k.to.0 << 4 | k.to.1]));
    }
    if let Some((_, to)) = s.side {
        side_door(&mut f, s.side_door, to, &mut portals);
    }
    if let Some((_, cell)) = s.exit {
        f.put(w + wm::POINTS + 32 * 2, &[cell.0, cell.1]);
        // Type 7, one-way (bit 5 clear); the door picture, open to anyone.
        f.thing(EXIT as usize, "EXIT", [0x07, PIC_DOOR as u8, 0, 0]);
        no_messages(&mut f, EXIT as usize);
    }
    if let Some(k) = s.lock {
        f.thing(KEY as usize, "KEY", [0x01, 1, 1, PIC_DOOR as u8]);
        // Access 2 (bits 6-7 of byte 1): open only to owners of byte 3's
        // thing; byte 2 bit 7: destroy it on passing.
        let destroy = if k.destroy { 0x80 } else { 0 };
        f.thing(LOCK as usize, "LOCK", [0x07, 0x80 | PIC_DOOR as u8, destroy, KEY]);
        no_messages(&mut f, LOCK as usize);
    }
    f.ascii(
        l.adventure + acs_core::layout::adventure::MAP_NAME,
        "TEST FIELD",
        20,
    );

    // An obstacle: type 10, the wall picture, no spell on a bump.
    if s.obstacle.is_some() {
        f.thing(OBSTACLE as usize, "BLOCK", [0x0A, PIC_WALL as u8, 0, 0]);
    }
    let mut items = s
        .obstacle
        .map(|(x, y)| vec![(x, y, OBSTACLE, 0)])
        .unwrap_or_default();
    // Treasures (type 1), value 1, the door picture.
    for (i, &w) in s.weights.iter().enumerate() {
        let n = FIRST_WEIGHT + i as u8;
        let (b0, b1) = weight_bytes(w).expect("weight");
        f.thing(n as usize, &format!("LOAD{}", i + 1), [b0, b1, 1, PIC_DOOR as u8]);
        items.push((s.room_entry.0 + 1 + i as u8, s.room_entry.1, n, 1));
    }
    for (i, &(x, y)) in s.takes.iter().enumerate() {
        let n = TAKE + i as u8;
        let (b0, b1) = s.take_weights.get(i).copied().unwrap_or((0x01, 1));
        f.thing(
            n as usize,
            &format!("THING{}", i + 1),
            [b0, b1, 1, PIC_DOOR as u8],
        );
        if s.quiet_takes {
            no_messages(&mut f, n as usize);
        }
        items.push((x, y, n, 1));
    }
    let wealthy = s
        .residents
        .iter()
        .chain(s.random_creature.iter())
        .any(|c| c.wealth > 0);
    if !s.gold.is_empty() || wealthy {
        // A treasure of weight 1 and value 1, the door picture; a placed
        // pile's item parameter is its size.
        f.thing(GOLD as usize, "GOLD", [0x01, 1, 1, PIC_DOOR as u8]);
        no_messages(&mut f, GOLD as usize);
    }
    // A pile is two records: the gold, then its size on square 15,14 (low
    // byte, high byte), as the editor writes them (docs/format-notes.md).
    for &(x, y, n) in &s.gold {
        items.push((x, y, GOLD, 0));
        let [lo, hi] = n.to_le_bytes();
        items.push((15, 14, lo, hi));
    }
    // Our blade, bow and mail (`KitSpec::bytes`): written when the
    // scenario gives their stats or anyone has them.
    let individuals: Vec<&Player> = s
        .player
        .iter()
        .chain(s.player2.iter())
        .chain(s.residents.iter().map(|c| &c.stats))
        .chain(s.random_creature.iter().map(|c| &c.stats))
        .chain(s.map_creatures.iter().map(|m| &m.creature.stats))
        .collect();
    let sword = s
        .residents
        .iter()
        .chain(s.random_creature.iter())
        .chain(s.map_creatures.iter().map(|m| &m.creature))
        .find_map(|c| c.sword);
    let mut top_record = None;
    for (kit, given, name, record) in [
        (Kit::Blade, s.blade, "BLADE", BLADE_RECORD),
        (Kit::Bow, s.bow, "BOW", BOW_RECORD),
        (Kit::Mail, s.mail, "MAIL", MAIL_RECORD),
    ] {
        let used = individuals.iter().any(|p| p.has(kit));
        if given.is_none() && !used {
            continue;
        }
        let mut spec = given.unwrap_or(KitSpec::default_for(kit));
        if kit == Kit::Blade && given.is_none() {
            if let Some(p) = sword {
                spec.power = p & 0x1F;
            }
        }
        let (props, ext) = spec.bytes(kit, record);
        f.thing(kit.thing() as usize, name, props);
        no_messages(&mut f, kit.thing() as usize);
        f.extended(None, record as usize, ext);
        top_record = top_record.max(Some(record as usize));
    }
    // Our magic item's record sits after the template's weapon records.
    if let (Some(top), true) = (top_record, s.item.is_some()) {
        let off = f.data[l.things + acs_core::layout::things::MAGIC_ITEM_OFFSET] as usize;
        assert!(
            off >= (top + 1) * 3,
            "the template's magic item records start at {off}, over our kit's"
        );
    }
    // The store and its stock, and the goods the players own: treasures
    // of weight 1, the door picture, of the values given.
    if let Some((x, y)) = s.store {
        f.thing(STORE as usize, "STORE", [0x0C, PIC_MARKER as u8, 0, 0]);
        items.push((x, y, STORE, 0));
    }
    let mut stock = [0u8; 14];
    let goods = s
        .player
        .iter()
        .chain(s.player2.iter())
        .map(|p| &p.goods)
        .max_by_key(|g| g.len());
    for (first, name, wares) in [
        (STOCK, "WARE", &s.stock),
        (GOODS, "GOOD", goods.unwrap_or(&Vec::new())),
    ] {
        assert!(wares.len() <= 12, "at most 12 {name}s");
        for (i, w) in wares.iter().enumerate() {
            let n = first + i as u8;
            let (x20, v) = value_bytes(w.value).expect("value");
            f.thing(
                n as usize,
                // Lettered (GOODA, GOODB, ..): names pack few digits.
                &format!("{name}{}", char::from(b'A' + i as u8)),
                [x20 | 0x01, 1, v, PIC_DOOR as u8],
            );
            no_messages(&mut f, n as usize);
            if first == STOCK {
                own_count(&mut stock, n, w.count);
            }
        }
    }
    // Treasures residents carry: things CARRY.., never placed.
    let mut next = CARRY;
    let mut first_carry = Vec::new();
    for c in s.residents.iter().chain(s.random_creature.iter()) {
        first_carry.push(next);
        for &w in &c.carry {
            assert!(next < BLADE, "at most {} carried treasures", BLADE - CARRY);
            let (b0, b1) = weight_bytes(w).expect("weight");
            f.thing(
                next as usize,
                &format!("BAG{}", next - CARRY + 1),
                [b0, b1, 1, PIC_DOOR as u8],
            );
            no_messages(&mut f, next as usize);
            next += 1;
        }
    }
    if let Some((at, _)) = s.exit {
        items.push((at.0, at.1, EXIT, 1));
    }
    if let Some(k) = s.lock {
        items.push((k.at.0, k.at.1, LOCK, 2));
    }
    if let Some((at, _)) = s.side {
        items.push((at.0, at.1, SIDE, 3));
    }
    room_things(&mut f, &s.room_things, &mut items);
    let [mut put0, put1] = puts(&mut f, &s.puts);
    put0.append(&mut items);
    let items = put0;
    for (n, c) in &s.masters {
        let c_base = l.creatures;
        let class = f.data[c_base + cr::CLASSES + *n as usize - 1] & 0x07;
        f.creature(*n as usize, &c.stats.name, class, c.record(74, CARRY));
    }
    // Residents: pictures 65, 66, .. (the players' is 64).
    let residents = s
        .residents
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let name: &'static str = Box::leak(c.stats.name.clone().into_boxed_str());
            (i, name, c.record(65 + i as u8, first_carry[i]))
        })
        .collect();
    // One region with one full-size room behind the map door.
    let mut rooms = vec![RoomSpec {
        name: "TEST ROOM",
        w: 15,
        h: 10,
        wall: PIC_WALL as u8,
        items,
        // Low 4 bits the chance, the next 3 which random creature (0).
        random: s.room_chance & 0x0F,
        ..RoomSpec::default()
    }];
    let random_creatures = s
        .random_creature
        .iter()
        .map(|c| {
            let name: &'static str = Box::leak(c.stats.name.clone().into_boxed_str());
            (0, name, c.record(70, first_carry[s.residents.len()]))
        })
        .collect();
    if s.side.is_some() {
        rooms.push(RoomSpec {
            name: "SIDE ROOM",
            w: 10,
            h: 8,
            wall: PIC_WALL as u8,
            random: s.side_chance & 0x0F,
            items: put1,
            ..RoomSpec::default()
        });
    }
    area_lists(&mut f, &s.area_lists);
    f.region(RegionSpec {
        name: "TEST REGION",
        rooms,
        portals,
        residents,
        random_creatures,
        store: stock,
        ..RegionSpec::default()
    });
    if s.side.is_some() && s.side_door == SideDoor::Region {
        f.region(RegionSpec {
            name: "FAR REGION",
            rooms: vec![RoomSpec {
                name: "FAR ROOM",
                w: 10,
                h: 8,
                wall: PIC_WALL as u8,
                ..RoomSpec::default()
            }],
            ..RegionSpec::default()
        });
    }
    f.build()
}

/// The side portal (thing `SIDE`, door table entry 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideDoor {
    /// One-way, into the side room (region 1, room 1).
    #[default]
    OneWay,
    /// The same with the two-way bit (property byte 0, bit 5) set.
    TwoWay,
    /// One-way, into room 0 (FAR ROOM, 10 x 8) of a second region.
    Region,
}

impl SideDoor {
    pub fn parse(t: &str) -> Result<Self, String> {
        match t {
            "one-way" => Ok(SideDoor::OneWay),
            "two-way" => Ok(SideDoor::TwoWay),
            "region" => Ok(SideDoor::Region),
            _ => Err(format!("{t}: want one-way, two-way or region")),
        }
    }
}

/// Defines the side portal and its door table entry, leading to `to`.
fn side_door(f: &mut Fixture, kind: SideDoor, to: (u8, u8), portals: &mut Vec<[u8; 2]>) {
    let (dest, byte0) = match kind {
        SideDoor::OneWay => (1 << 4 | 1, 0x07),
        SideDoor::TwoWay => (1 << 4 | 1, 0x27),
        SideDoor::Region => (2 << 4, 0x07),
    };
    portals.push([dest, to.0 << 4 | to.1]);
    f.thing(SIDE as usize, "SIDEDOOR", [byte0, PIC_DOOR as u8, 0, 0]);
    no_messages(f, SIDE as usize);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_basic_decodes() {
        let img = move_basic(&MoveBasic::default(), None);
        let adv = acs_core::decode(&img).expect("decodes").adventure;
        let m = &adv.world;
        assert_eq!((m.start.x, m.start.y), (12, 12));
        assert_eq!(m.tiles[12][12], 0);
        assert_eq!(m.tiles[5][12], 1);
        assert_eq!(m.terrain[0].name, "FIELD");
        assert_eq!(m.tiles[14][15], 2);
        assert_eq!(m.doors.len(), 1);
        let room = &adv.regions[0].rooms[0];
        assert_eq!((room.width, room.height), (15, 10));
        assert_eq!(adv.pictures[70].pixel(3, 9), 3);
        assert!(adv.pictures[0].is_blank());
        assert_eq!(m.tiles[14][27], 3);
        assert_eq!(m.tiles[14][9], 4);
        assert!(adv.retired_players.is_empty());
    }

    #[test]
    fn puts_and_masters_decode() {
        let s = MoveBasic {
            side: Some(((7, 4), (2, 4))),
            puts: vec![
                Put::parse("104=48460E3C@6,4").unwrap(),
                Put::parse("60=01010101").unwrap(),
                Put::parse("60@6,4,0/s3,3,7").unwrap(),
            ],
            masters: vec![master("5:name=ZED,spd=4,align=enemy").unwrap()],
            ..MoveBasic::default()
        };
        assert!(Put::parse("104=4846@1,1").is_err());
        let img = move_basic(&s, None);
        let adv = acs_core::decode(&img).expect("decodes").adventure;
        let t = &adv.things[103];
        assert_eq!(t.raw, [0x48, 0x46, 0x0E, 0x3C]);
        assert!(matches!(t.kind, acs_core::model::ThingKind::Space { .. }));
        let r0: Vec<(u16, u8, u8)> = adv.regions[0].rooms[0]
            .items
            .iter()
            .map(|i| (i.thing, i.x, i.y))
            .collect();
        assert_eq!(&r0[..2], &[(104, 6, 4), (60, 6, 4)]);
        let r1 = &adv.regions[0].rooms[1].items;
        assert_eq!((r1[0].thing, r1[0].x, r1[0].y, r1[0].parameter), (60, 3, 3, 7));
        let c = &adv.creatures[4];
        assert_eq!(c.name, "ZED");
        assert_eq!(c.speed, 4);
    }

    #[test]
    fn the_store_its_stock_and_the_goods_decode() {
        let s = MoveBasic {
            player: Some(Player::default().with("gold=1234,goods=100+40x2").unwrap()),
            store: Some((6, 4)),
            stock: Ware::list("10+300x3+60").unwrap(),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let r = &adv.regions[0];
        let stock: Vec<(u16, u8)> = r.store.iter().map(|p| (p.thing, p.count)).collect();
        assert_eq!(stock, [(1, 1), (2, 3), (3, 1)]);
        assert!(r.rooms[0]
            .items
            .iter()
            .any(|i| (i.x, i.y, i.thing) == (6, 4, u16::from(STORE))));
        assert!(matches!(
            adv.things[82].kind,
            acs_core::model::ThingKind::Store { .. }
        ));
        let value = |n: usize| match &adv.things[n - 1].kind {
            acs_core::model::ThingKind::Treasure { carry, .. } => {
                (adv.things[n - 1].name.clone(), carry.value)
            }
            k => panic!("{k:?}"),
        };
        assert_eq!(value(2), ("WAREB".into(), 300));
        assert_eq!(value(14), ("GOODB".into(), 40));
        let p = &adv.retired_players[0];
        assert_eq!(p.wealth, 1234);
        let owned: Vec<(u16, u8)> = p.possessions.iter().map(|p| (p.thing, p.count)).collect();
        assert_eq!(owned, [(13, 1), (14, 2)]);
        assert!(Ware::parse("301").is_err() && Ware::parse("5x4").is_err());
        assert!(Player::default().with("gold=25001").is_err());
    }

    #[test]
    fn retired_player_decodes_with_its_stats() {
        let s = MoveBasic {
            player: Some(Player::default().with("spd=15,str=20,pow=40").unwrap()),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let [p] = adv.retired_players.as_slice() else {
            panic!("one retired player");
        };
        assert_eq!(p.name, "T");
        assert_eq!((p.speed, p.strength, p.power, p.constitution), (15, 20, 40, 11));
        assert_eq!((p.x, p.y, p.region), (12, 12, 0));
        assert_eq!(p.picture, Some(64));
        assert!(Player::default().with("spd=16").is_err());
    }

    #[test]
    fn the_kit_decodes_as_written() {
        use acs_core::model::{MagicDefense, ThingKind};
        let s = MoveBasic {
            player: Some(
                Player::default()
                    .with("hold=blade,wear=mail,own=bow,armor=40,md=1")
                    .unwrap(),
            ),
            residents: vec![Resident::parse("name=E,hold=bow,own=blade,md=3").unwrap()],
            blade: Some(KitSpec::parse(Kit::Blade, "power=12,adj=-10,break=15,once=1").unwrap()),
            bow: Some(KitSpec::parse(Kit::Bow, "power=6,range=7,adj=20,magic=1").unwrap()),
            mail: Some(KitSpec::parse(Kit::Mail, "power=4,adj=-30,break=5,magic=1").unwrap()),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let [p] = adv.retired_players.as_slice() else {
            panic!("one retired player");
        };
        let owned = |c: &acs_core::model::Creature| {
            let mut v: Vec<u16> = c.possessions.iter().map(|p| p.thing).collect();
            v.sort();
            v
        };
        assert_eq!(
            (p.weapon, p.armor, p.armor_skill),
            (BLADE as u16, MAIL as u16, 40)
        );
        assert_eq!(p.magic_defense, MagicDefense::NonMagicHalfDamage);
        assert_eq!(owned(p), vec![MAIL as u16, BOW as u16, BLADE as u16]);
        let e = adv.regions[0].residents.iter().find(|c| c.in_use).unwrap();
        assert_eq!((e.weapon, e.armor), (BOW as u16, 0));
        assert_eq!(e.magic_defense, MagicDefense::MagicHalfDamage);
        assert_eq!(owned(e), vec![BOW as u16, BLADE as u16]);
        let kind = |n: u8| adv.things[n as usize - 1].kind.clone();
        let ThingKind::MeleeWeapon {
            stats,
            disappears_after_use,
            ..
        } = kind(BLADE)
        else {
            panic!("the blade")
        };
        assert_eq!(
            (
                stats.power,
                stats.attack_adjustment,
                stats.break_chance,
                stats.magic
            ),
            (12, -10, 15, false)
        );
        assert!(disappears_after_use && stats.usable_by_anyone);
        let ThingKind::MissileWeapon { stats, .. } = kind(BOW) else {
            panic!("the bow")
        };
        assert_eq!(
            (stats.power, stats.range, stats.attack_adjustment, stats.magic),
            (6, Some(7), 20, true)
        );
        let ThingKind::Armor { stats, .. } = kind(MAIL) else {
            panic!("the mail")
        };
        assert_eq!(
            (
                stats.power,
                stats.attack_adjustment,
                stats.break_chance,
                stats.magic
            ),
            (4, -30, 5, true)
        );
        assert!(KitSpec::parse(Kit::Blade, "adj=-40").is_err());
        assert!(KitSpec::parse(Kit::Mail, "adj=-65").is_ok());
        assert!(KitSpec::parse(Kit::Bow, "power=16").is_err());
        assert!(Player::default().with("hold=mail").is_err());
        assert!(Player::default().with("md=4").is_err());
    }

    #[test]
    fn obstacle_is_placed_in_the_room() {
        let s = MoveBasic {
            obstacle: Some((5, 4)),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let room = &adv.regions[0].rooms[0];
        assert_eq!(room.items.len(), 1);
        let it = &room.items[0];
        assert_eq!((it.x, it.y, it.thing), (5, 4, OBSTACLE as u16));
        let t = &adv.things[OBSTACLE as usize - 1];
        assert!(matches!(t.kind, acs_core::model::ThingKind::Obstacle { .. }));
    }

    #[test]
    fn weight_row_decodes_with_its_weights() {
        let s = MoveBasic {
            weights: vec![400, 100, 1],
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let room = &adv.regions[0].rooms[0];
        let got: Vec<(u8, i32)> = room
            .items
            .iter()
            .map(|it| match &adv.things[it.thing as usize - 1].kind {
                acs_core::model::ThingKind::Treasure { carry, .. } => (it.x, carry.weight),
                k => panic!("{k:?}"),
            })
            .collect();
        assert_eq!(got, vec![(5, 400), (6, 100), (7, 1)]);
        assert!(weight_bytes(401).is_err());
    }

    #[test]
    fn residents_decode_where_and_as_written() {
        use acs_core::model::Alignment;
        let s = MoveBasic {
            residents: vec![
                Resident::parse("name=A,x=8,y=2").unwrap(),
                Resident::parse("name=BB,x=2,y=7,spd=5,align=enemy,aggressive=1,brave=1").unwrap(),
            ],
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let live: Vec<_> = adv.regions[0].residents.iter().filter(|c| c.in_use).collect();
        let [a, b] = live.as_slice() else {
            panic!("two residents, got {}", live.len());
        };
        assert_eq!((a.name.as_str(), a.x, a.y, a.room, a.region), ("A", 8, 2, 0, 1));
        assert_eq!(
            (a.speed, a.strategy.alignment, a.strategy.aggressive),
            (3, Alignment::Friend, false)
        );
        assert_eq!((b.name.as_str(), b.x, b.y, b.speed), ("BB", 2, 7, 5));
        assert_eq!(b.strategy.alignment, Alignment::Enemy);
        assert!(b.strategy.aggressive && b.strategy.brave);
        assert_eq!((a.constitution, a.life_force), (10, 10));
        assert!(Resident::parse("align=pirate").is_err());
        // Resident 0's picture is 4 x 12 screen pixels from 2,2, resident
        // 1's 12 x 4 (pixels are double width: 8 a row).
        let pa = &adv.pictures[65];
        assert_eq!(
            (pa.pixel(0, 5), pa.pixel(1, 5), pa.pixel(2, 5), pa.pixel(3, 5)),
            (0, 3, 3, 0)
        );
        assert_eq!(
            (pa.pixel(1, 1), pa.pixel(1, 2), pa.pixel(1, 13), pa.pixel(1, 14)),
            (0, 3, 3, 0)
        );
        let pb = &adv.pictures[66];
        assert_eq!(
            (pb.pixel(1, 3), pb.pixel(6, 3), pb.pixel(7, 3), pb.pixel(6, 6)),
            (3, 3, 0, 0)
        );
    }

    #[test]
    fn residents_carry_gold_and_treasures_and_gold_lies_in_the_room() {
        let s = MoveBasic {
            residents: vec![
                Resident::parse("name=A,gold=300,carry=400+1").unwrap(),
                Resident::parse("name=B,room=1,x=3,y=3,carry=20").unwrap(),
            ],
            side: Some(((7, 4), (2, 4))),
            gold: vec![(2, 7, 10)],
            takes: vec![(12, 2)],
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let live: Vec<_> = adv.regions[0].residents.iter().filter(|c| c.in_use).collect();
        let [a, b] = live.as_slice() else {
            panic!("two residents, got {}", live.len());
        };
        assert_eq!(a.wealth, 300);
        let owned =
            |c: &acs_core::model::Creature| -> Vec<u16> { c.possessions.iter().map(|p| p.thing).collect() };
        assert_eq!(owned(a), vec![50, 51]);
        assert_eq!((b.room, owned(b)), (1, vec![52]));
        assert_eq!(adv.things[49].name, "BAG1");
        let s2 = MoveBasic {
            residents: vec![Resident::parse("name=E,sword=12").unwrap()],
            ..MoveBasic::default()
        };
        let adv2 = acs_core::decode(&move_basic(&s2, None))
            .expect("decodes")
            .adventure;
        let e = adv2.regions[0].residents.iter().find(|c| c.in_use).unwrap();
        assert_eq!((e.weapon, owned(e)), (u16::from(BLADE), vec![u16::from(BLADE)]));
        let acs_core::model::ThingKind::MeleeWeapon { stats, .. } = &adv2.things[58].kind else {
            panic!("{:?}", adv2.things[58].kind)
        };
        assert_eq!(
            (stats.power, stats.break_chance, stats.attack_adjustment),
            (12, 0, 0)
        );
        assert_eq!(adv.things[80].name, "GOLD");
        let items = &adv.regions[0].rooms[0].items;
        assert!(items
            .iter()
            .any(|i| (i.x, i.y, i.thing, i.gold) == (2, 7, 81, Some(10))));
        assert!(
            !items.iter().any(|i| (i.x, i.y) == (15, 14)),
            "amount records folded"
        );
        assert!(items
            .iter()
            .any(|i| (i.x, i.y, i.thing) == (12, 2, u16::from(TAKE))));
    }

    #[test]
    fn random_creature_and_room_chance() {
        let s = MoveBasic {
            random_creature: Some(Resident::parse("name=RR,spd=2").unwrap()),
            room_chance: 15,
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let r = &adv.regions[0];
        assert_eq!((r.rooms[0].random_chance, r.rooms[0].random_creature), (75, 0));
        let c = &r.random_creatures[0];
        assert!(c.in_use);
        assert_eq!((c.name.as_str(), c.speed), ("RR", 2));
    }

    #[test]
    fn area_lists_replace_the_map_tail() {
        let s = MoveBasic {
            area_lists: vec![(1, vec![(0, 5, 82, 0), (7, 5, AREA_THING, 1)]), (3, vec![])],
            ..MoveBasic::default()
        };
        let img = move_basic(&s, None);
        let l = &acs_core::layout::C64;
        let t = &img.data[l.world_map + AREA_LISTS..][..13];
        // Room 0 empty, area 1 two items, areas 2..4 empty.
        assert_eq!(t, [2, 0, 8, 0, 0x05, 82, 0, 0x75, AREA_THING, 1, 2, 0, 2]);
        let adv = acs_core::decode(&img).expect("decodes").adventure;
        assert_eq!(adv.things[AREA_THING as usize - 1].name, "AREATHINGA");
    }

    #[test]
    fn map_creatures_and_the_patch_decode() {
        let s = MoveBasic {
            map_creatures: vec![
                MapCreature::parse("name=WOLF,spd=4,align=enemy,terrain=5,chance=15").unwrap(),
                MapCreature::parse("name=HARE,chance=4").unwrap(),
            ],
            patch: Some((13, 10, 16, 12)),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let w = &adv.world;
        let c = &w.random_creatures;
        assert!(c[0].creature.in_use && c[1].creature.in_use && !c[2].creature.in_use);
        assert_eq!((c[0].creature.name.as_str(), c[0].creature.speed), ("WOLF", 4));
        assert_eq!((c[0].terrain, c[0].chance), (5, 60));
        assert_eq!(
            (c[1].creature.name.as_str(), c[1].terrain, c[1].chance),
            ("HARE", 0, 8)
        );
        assert_eq!(w.tiles[10][13], PATCH_TERRAIN);
        assert_eq!(w.tiles[12][16], PATCH_TERRAIN);
        assert_eq!(w.tiles[12][17], 0);
        assert_eq!(w.tiles[14][15], 2, "the marker stays");
        assert_eq!(w.terrain[PATCH_TERRAIN as usize].name, "GRASS");
    }

    #[test]
    fn side_room_and_its_portal() {
        use acs_core::model::ThingKind;
        let s = MoveBasic {
            side: Some(((7, 4), (2, 4))),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let r = &adv.regions[0];
        assert!(!r.rooms[1].deleted && r.rooms[2].deleted);
        assert_eq!(
            (r.rooms[1].name.as_str(), r.rooms[1].width, r.rooms[1].height),
            ("SIDE ROOM", 10, 8)
        );
        let door = r.rooms[0]
            .items
            .iter()
            .find(|it| (it.x, it.y) == (7, 4))
            .expect("portal");
        assert_eq!(door.thing, u16::from(SIDE));
        assert!(
            matches!(adv.things[SIDE as usize - 1].kind, ThingKind::Portal { .. }),
            "{:?}",
            adv.things[SIDE as usize - 1].kind
        );
        // Region 1, room 1; square 2,4.
        assert_eq!(r.portal_table[3], [0x11, 0x24]);
    }

    #[test]
    fn side_door_kinds() {
        use acs_core::model::ThingKind;
        for (kind, two, dest, regions) in [
            (SideDoor::TwoWay, true, [0x11, 0x24], 1),
            (SideDoor::Region, false, [0x20, 0x24], 2),
        ] {
            let s = MoveBasic {
                side: Some(((7, 4), (2, 4))),
                side_door: kind,
                ..MoveBasic::default()
            };
            let adv = acs_core::decode(&move_basic(&s, None))
                .expect("decodes")
                .adventure;
            assert_eq!(adv.regions.len(), regions);
            assert_eq!(adv.regions[0].portal_table[3], dest);
            let ThingKind::Portal { two_way, .. } = adv.things[SIDE as usize - 1].kind else {
                panic!("not a portal");
            };
            assert_eq!(two_way, two);
        }
        let s = MoveBasic {
            side: Some(((7, 4), (2, 4))),
            side_door: SideDoor::Region,
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let far = &adv.regions[1].rooms[0];
        assert_eq!((far.name.as_str(), far.width, far.height), ("FAR ROOM", 10, 8));
    }

    #[test]
    fn loose_has_its_doors_things_and_two_players() {
        use acs_core::model::{Access, ThingKind};
        let mut s = MoveBasic::loose("", true, true).unwrap();
        s.player2 = Some(Player::default().with("name=U,spd=3,wis=9").unwrap());
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let [p, q] = adv.retired_players.as_slice() else {
            panic!("two retired players");
        };
        assert_eq!((p.name.as_str(), p.speed, p.wisdom), ("T", 6, 20));
        assert_eq!((q.name.as_str(), q.speed, q.wisdom), ("U", 3, 9));
        let mut owned: Vec<u16> = p.possessions.iter().map(|o| o.thing).collect();
        owned.sort();
        assert_eq!(owned, vec![KEY as u16, ITEM as u16]);
        assert!(q.possessions.is_empty());
        let room = &adv.regions[0].rooms[0];
        let at = |x, y| {
            room.items
                .iter()
                .find(|it| (it.x, it.y) == (x, y))
                .map(|it| it.thing)
        };
        assert_eq!(at(3, 4), Some(TAKE as u16));
        assert_eq!(at(2, 4), Some(TAKE as u16 + 1));
        assert_eq!(at(4, 5), Some(EXIT as u16));
        assert_eq!(at(4, 3), Some(LOCK as u16));
        match &adv.things[LOCK as usize - 1].kind {
            ThingKind::Portal {
                access,
                destroy_needed_thing,
                two_way,
                ..
            } => {
                assert!(matches!(access, Access::OwnersOf { thing } if *thing == KEY as u16));
                assert!(*destroy_needed_thing);
                assert!(!two_way);
            }
            k => panic!("{k:?}"),
        }
        let dest = |x, y| {
            room.items
                .iter()
                .find(|it| (it.x, it.y) == (x, y))
                .and_then(|it| it.destination)
        };
        use acs_core::model::Destination as D;
        assert_eq!(dest(4, 5), Some(D::WorldMap { x: 20, y: 12 }));
        assert!(matches!(
            dest(4, 3),
            Some(D::Room {
                region: 1,
                room: 0,
                x: 6,
                y: 7
            })
        ));
    }

    #[test]
    fn take_weights_decode() {
        let mut s = MoveBasic::loose("", false, false).unwrap();
        s.take_weights = vec![take_weight("x20:240").unwrap(), take_weight("240").unwrap()];
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        for (n, raw) in [(TAKE, (0x41, 12)), (TAKE + 1, (0x01, 240))] {
            match &adv.things[n as usize - 1].kind {
                acs_core::model::ThingKind::Treasure { carry, .. } => assert_eq!(carry.weight, 240),
                k => panic!("{k:?}"),
            }
            assert_eq!(s.take_weights[(n - TAKE) as usize], raw);
        }
        assert!(take_weight("x20:250").is_err());
    }

    #[test]
    fn room_things_decode() {
        use acs_core::model::ThingKind;
        let s = MoveBasic {
            room_things: ["custom-obstacle:5,4", "space:6,5", "custom-space:6,3"]
                .iter()
                .map(|t| room_thing(t).unwrap())
                .collect(),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let room = &adv.regions[0].rooms[0];
        let at = |x, y| {
            room.items
                .iter()
                .find(|i| (i.x, i.y) == (x, y))
                .expect("placed")
                .thing as usize
        };
        assert!(matches!(
            adv.things[at(5, 4) - 1].kind,
            ThingKind::CustomObstacle { .. }
        ));
        assert!(matches!(adv.things[at(6, 5) - 1].kind, ThingKind::Space { .. }));
        assert!(matches!(
            adv.things[at(6, 3) - 1].kind,
            ThingKind::CustomSpace { .. }
        ));
        assert!(room_thing("portal:1,1").is_err());
    }

    #[test]
    fn map_bytes_write_into_the_map_block() {
        let mut img = move_basic(&MoveBasic::default(), None);
        map_bytes(&mut img, "806:0042").unwrap();
        let w = acs_core::layout::C64.world_map;
        assert_eq!(&img.data[w + 0x806..w + 0x808], &[0x00, 0x42]);
        assert!(map_bytes(&mut img, "806:004").is_err());
        assert!(map_bytes(&mut img, "BFF:0000").is_err());
    }

    #[test]
    fn may_add_sets_the_count() {
        let mut img = move_basic(&MoveBasic::default(), None);
        may_add(&mut img, "59:1").unwrap();
        may_add(&mut img, "2:0").unwrap();
        let adv = acs_core::decode(&img).expect("decodes").adventure;
        assert_eq!(adv.things[58].acs_may_add, 1);
        assert_eq!(adv.things[1].acs_may_add, 0);
        assert!(may_add(&mut img, "0:1").is_err());
        assert!(may_add(&mut img, "5:16").is_err());
    }

    #[test]
    fn long_message_writes_the_text() {
        let mut img = move_basic(&MoveBasic::default(), None);
        long_message(&mut img, "3:ONE LINE").unwrap();
        let at = acs_core::layout::C64.long_message(2);
        assert_eq!(img.data[at], b'O' - 64);
        assert_eq!(img.data[at + 3], b' ');
        assert_eq!(img.data[at + 255], b' ');
        assert!(long_message(&mut img, "0:X").is_err());
        assert!(long_message(&mut img, "3").is_err());
    }

    #[test]
    fn item_once_sets_disappears_after_use() {
        let s = MoveBasic {
            player: Some(Player::default()),
            item: Some((LONG_MESSAGE, 2)),
            ..MoveBasic::default()
        };
        let mut img = move_basic(&s, None);
        item_once(&mut img);
        let adv = acs_core::decode(&img).expect("decodes").adventure;
        match &adv.things[ITEM as usize - 1].kind {
            acs_core::model::ThingKind::MagicItem {
                disappears_after_use,
                on_use,
                ..
            } => assert!(*disappears_after_use && *on_use),
            k => panic!("{k:?}"),
        }
    }

    #[test]
    fn item_when_sets_the_triggers() {
        let s = MoveBasic {
            player: Some(Player::default()),
            item: Some((LONG_MESSAGE, 2)),
            ..MoveBasic::default()
        };
        let mut img = move_basic(&s, None);
        item_when(&mut img, "pickup+drop").unwrap();
        assert!(item_when(&mut img.clone(), "bump").is_err());
        let adv = acs_core::decode(&img).expect("decodes").adventure;
        match &adv.things[ITEM as usize - 1].kind {
            acs_core::model::ThingKind::MagicItem {
                on_use,
                on_pickup,
                on_drop,
                picture,
                ..
            } => {
                assert!(!*on_use && *on_pickup && *on_drop);
                assert_eq!(*picture as usize, PIC_DOOR);
            }
            k => panic!("{k:?}"),
        }
    }

    #[test]
    fn the_player_owns_the_spell() {
        let s = MoveBasic {
            player: Some(Player::default()),
            spells: vec![Spell::parse("20").unwrap(), Spell::parse("0:7:0x8A").unwrap()],
            item: Some((LONG_MESSAGE, 2)),
            ..MoveBasic::default()
        };
        let adv = acs_core::decode(&move_basic(&s, None))
            .expect("decodes")
            .adventure;
        let p = &adv.retired_players[0];
        let mut owned: Vec<u16> = p.possessions.iter().map(|q| q.thing).collect();
        owned.sort();
        assert_eq!(owned, vec![ITEM as u16, SPELL as u16 - 1, SPELL as u16]);
        match &adv.things[SPELL as usize - 2].kind {
            acs_core::model::ThingKind::MagicSpell { power, action, .. } => {
                assert_eq!(*power, 0);
                assert_eq!(action.kind, acs_core::model::SpellActionKind::ChangePower);
                assert_eq!(acs_engine::magic::amount(action.parameter), (-10, false));
            }
            k => panic!("{k:?}"),
        }
        match &adv.things[ITEM as usize - 1].kind {
            acs_core::model::ThingKind::MagicItem { action, on_use, .. } => {
                assert!(*on_use);
                assert_eq!(action.kind, acs_core::model::SpellActionKind::LongMessage);
                assert_eq!(action.parameter, 2);
            }
            k => panic!("{k:?}"),
        }
        match &adv.things[SPELL as usize - 1].kind {
            acs_core::model::ThingKind::MagicSpell { power, action, .. } => {
                assert_eq!(*power, 20);
                assert_eq!(action.kind, acs_core::model::SpellActionKind::LongMessage);
            }
            k => panic!("{k:?}"),
        }
    }

    fn fnv(data: &[u8]) -> u64 {
        data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
            (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
        })
    }

    /// Scenarios `check` passes. Their disks' hashes were taken before
    /// `check` existed: validation changes no valid layout.
    fn valid_scenarios() -> Vec<(&'static str, MoveBasic)> {
        let p = |t: &str| Player::default().with(t).unwrap();
        let r = |t: &str| Resident::parse(t).unwrap();
        vec![
            ("default", MoveBasic::default()),
            (
                "busy",
                MoveBasic {
                    player: Some(p("spd=15,goods=5+7x2")),
                    player2: Some(p("name=U,goods=5+7x2")),
                    spells: (0..2)
                        .map(|i| Spell {
                            cost: 5 + i,
                            action: 10,
                            param: 1,
                        })
                        .collect(),
                    item: Some((10, 2)),
                    weights: vec![400, 100, 1, 99, 100, 100, 200],
                    takes: vec![(3, 4), (2, 4)],
                    obstacle: Some((5, 4)),
                    residents: (0..5).map(|i| r(&format!("x={},y=6,carry=3", 3 + i))).collect(),
                    random_creature: Some(r("x=2,y=2")),
                    room_chance: 15,
                    side: Some(((7, 4), (2, 4))),
                    gold: vec![(9, 4, 35)],
                    store: Some((10, 6)),
                    stock: Ware::list("10+20x2").unwrap(),
                    ..MoveBasic::default()
                },
            ),
            ("loose", MoveBasic::loose("", true, true).unwrap()),
        ]
    }

    #[test]
    fn check_changes_no_valid_layout() {
        let want: [u64; 3] = [
            0x7129_6eac_3919_b07b,
            0x9240_ba5c_04d9_ca54,
            0x4d8d_3280_9c31_01b2,
        ];
        let got: Vec<u64> = valid_scenarios()
            .iter()
            .map(|(name, s)| {
                s.check().unwrap_or_else(|e| panic!("{name}: {e}"));
                fnv(&move_basic(s, None).data)
            })
            .collect();
        assert_eq!(got, want, "{got:#x?}");
    }

    #[test]
    fn check_refuses_colliding_things() {
        let refused = |s: MoveBasic, what: &str| {
            let e = s.check().expect_err(what);
            assert!(e.contains(what), "{e}");
        };
        let spells = |n: usize| {
            (0..n)
                .map(|_| Spell {
                    cost: 1,
                    action: 10,
                    param: 1,
                })
                .collect::<Vec<_>>()
        };
        let base = MoveBasic::default;
        // Spell 11 is thing 70, the item's.
        refused(
            MoveBasic {
                spells: spells(11),
                item: Some((10, 2)),
                ..base()
            },
            "the magic item",
        );
        let ten = MoveBasic {
            spells: spells(10),
            item: Some((10, 2)),
            ..base()
        };
        assert!(ten.check().is_ok());
        // Past 48 spells the player can't own them.
        refused(
            MoveBasic {
                spells: spells(49),
                ..base()
            },
            "at most 48",
        );
        // The weight row's tenth is thing 80, the first spell's.
        refused(
            MoveBasic {
                weights: vec![1; 10],
                spells: spells(1),
                ..base()
            },
            "weight 10",
        );
        // The tenth take is the loose key.
        let mut l = MoveBasic::loose("", true, false).unwrap();
        l.takes = (0..10).map(|i| (i, 1)).collect();
        refused(l, "the key");
        // Residents past the six shapes, and the sixth beside the random
        // creature.
        let r = |x: u8| Resident::parse(&format!("x={x},y=6")).unwrap();
        refused(
            MoveBasic {
                residents: (0..7).map(r).collect(),
                ..base()
            },
            "at most 6",
        );
        refused(
            MoveBasic {
                residents: (0..6).map(r).collect(),
                random_creature: Some(r(9)),
                ..base()
            },
            "picture 70",
        );
        // Two players with different goods; one with none is fine.
        let p = |t: &str| Player::default().with(t).unwrap();
        refused(
            MoveBasic {
                player: Some(p("goods=5")),
                player2: Some(p("name=U,goods=6")),
                ..base()
            },
            "goods differ",
        );
        let one = MoveBasic {
            player: Some(p("goods=5")),
            player2: Some(p("name=U")),
            ..base()
        };
        assert!(one.check().is_ok());
    }
}
