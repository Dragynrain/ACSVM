// SPDX-License-Identifier: GPL-3.0-or-later

//! `acs remake` (docs/sharing.md 5.1): an original adventure as an
//! Extended bundle, its stock pictures, names and ratings swapped for a
//! kit's by a map that stays outside the repository.

use crate::obj::{Obj, Problems};
use crate::{classic_pixels, library, Folder, Library, Problem};
use acs_bundle::{Art, Bundle, Manifest};
use acs_core::encode::{thing_props, PropFlags};
use acs_core::graphics::Picture;
use acs_core::limits::Profile;
use acs_core::model::{Adventure, Creature, Thing, ThingKind};
use std::collections::BTreeMap;
use toml::Table;

/// The map, as problems name it.
pub const MAP: &str = "map.toml";

/// Atlas places to a row (as `acs build`'s atlas).
const PER_ROW: usize = 16;

/// What a remake did, for the command's report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Stock pictures replaced by kit pictures.
    pub pictures: usize,
    /// The author's own pictures kept.
    pub own: usize,
    /// Stock pictures nothing shows, blanked.
    pub dropped: usize,
    /// Things renamed or re-rated.
    pub things: usize,
    /// Creatures renamed or re-rated (every copy counted).
    pub creatures: usize,
}

/// `adv` remade by `map` (the text of MAP.toml) with `kit`'s entries: the
/// bundle, checked and read back, or every problem found.
pub fn remake(adv: &Adventure, map: &str, kit: &Folder) -> Result<(Bundle, Report), Vec<Problem>> {
    let lib = library(kit)?;
    let p = Problems::default();
    let out = run(adv, map, &lib, &p);
    let mut problems = p.0.into_inner();
    match out {
        Some(b) if problems.is_empty() => Ok(b),
        _ => {
            if problems.is_empty() {
                problems.push(Problem {
                    file: MAP.into(),
                    at: String::new(),
                    message: "nothing made".into(),
                });
            }
            Err(problems)
        }
    }
}

fn run(original: &Adventure, map: &str, lib: &Library, p: &Problems) -> Option<(Bundle, Report)> {
    if original.profile != Profile::Classic {
        p.push(
            MAP,
            "",
            "the adventure is Extended already; a remake starts from an original",
        );
        return None;
    }
    let t: Table = match map.parse() {
        Ok(t) => t,
        Err(e) => {
            p.push(MAP, "", e.to_string().trim_end().to_string());
            return None;
        }
    };
    let o = Obj::new(&t, MAP, "", p);
    let license = o.need_str("license").unwrap_or_default().to_string();
    let name = o.str("name").map_or_else(|| original.name.clone(), String::from);
    let byline = o
        .str("byline")
        .map_or_else(|| original.byline.clone(), String::from);
    let mut credits = Vec::new();
    for v in o.array("credits") {
        match v.as_str() {
            Some(s) => credits.push(s.to_string()),
            None => o.err("credits: should be a list of text"),
        }
    }
    let count = original.pictures.len();
    let numbers = |field: &str| -> Vec<bool> {
        let mut out = vec![false; count];
        for v in o.array(field) {
            match v.as_integer().filter(|n| (0..count as i64).contains(n)) {
                Some(n) => out[n as usize] = true,
                None => o.err(format!(
                    "{field}: {v} is not a picture number, 0..{}",
                    count.saturating_sub(1)
                )),
            }
        }
        out
    };
    let own = numbers("own");
    let drop = numbers("drop");
    let mut stock: BTreeMap<usize, &str> = BTreeMap::new();
    if let Some(s) = o.table("stock") {
        for (k, v) in s {
            let at = format!("[stock] {k}");
            let Some(n) = k.parse::<usize>().ok().filter(|&n| n < count) else {
                p.push(
                    MAP,
                    &at,
                    format!("not a picture number, 0..{}", count.saturating_sub(1)),
                );
                continue;
            };
            match v.as_str() {
                Some(key) => {
                    stock.insert(n, key);
                }
                None => p.push(MAP, &at, "should be a kit picture's key, or \"\" for none yet"),
            }
        }
    }
    let hd = o.bool_or("hd", true);
    let things = o.array("thing");
    let creatures = o.array("creature");
    o.done();

    let mut adv = original.clone();
    adv.profile = Profile::Extended;
    let mut report = Report::default();

    // Every picture accounted for (5.1).
    for (n, pic) in original.pictures.iter().enumerate() {
        let at = format!("picture {n}");
        let lists = [
            (own[n], "own"),
            (drop[n], "drop"),
            (stock.contains_key(&n), "stock"),
        ];
        let named: Vec<&str> = lists.iter().filter(|l| l.0).map(|l| l.1).collect();
        match named.as_slice() {
            [] if !pic.is_blank() => p.push(
                MAP,
                &at,
                "in none of own, drop and stock: list it in one (a drawing can't go through unlisted)",
            ),
            [] => {}
            [_] => {}
            more => p.push(MAP, &at, format!("in more than one list: {}", more.join(", "))),
        }
        if own[n] && named.len() == 1 {
            report.own += 1;
        }
    }

    // Dropped pictures: blanked, once nothing shows them.
    let shown = shown_by(original);
    for (n, d) in drop.iter().enumerate() {
        if !d {
            continue;
        }
        let at = format!("picture {n}");
        match shown.get(&(n as u16)) {
            Some(who) => p.push(MAP, &at, format!("dropped, but {who} shows it")),
            None => {
                let pic = &mut adv.pictures[n];
                pic.pixels.iter_mut().for_each(|x| *x = 0);
                report.dropped += 1;
            }
        }
    }

    // Stock pictures take kit pictures.
    let tile = lib.tile;
    let rows = stock.len().div_ceil(PER_ROW).max(1);
    let (width, height) = (PER_ROW as u32 * tile, rows as u32 * tile);
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    let mut places = BTreeMap::new();
    let row = tile as usize * 4;
    for (i, (&n, &key)) in stock.iter().enumerate() {
        let at = format!("[stock] {n}");
        if key.is_empty() {
            p.push(MAP, &at, "stock, and no kit picture for it yet");
            continue;
        }
        let Some(px) = lib.pictures.get(key) else {
            p.push(MAP, &at, format!("the kit has no picture {key:?}"));
            continue;
        };
        let (cx, cy) = ((i % PER_ROW) * tile as usize, (i / PER_ROW) * tile as usize);
        for y in 0..tile as usize {
            let dst = ((cy + y) * width as usize + cx) * 4;
            rgba[dst..dst + row].copy_from_slice(&px[y * row..(y + 1) * row]);
        }
        places.insert(n as u16, i as u32);
        adv.pictures[n] = classic_pixels(px, tile as usize, &adv.palette);
        report.pictures += 1;
    }

    // Things.
    for (i, v) in things.iter().enumerate() {
        let Some(e) = v.as_table() else {
            p.push(
                MAP,
                &format!("thing {}", i + 1),
                "each [[thing]] should be a table",
            );
            continue;
        };
        let c = Obj::new(e, MAP, format!("thing {}", i + 1), p);
        let number = c.need_int("number", 1, i64::from(u16::MAX));
        let kit = c.str("kit");
        let new_name = c.str("name");
        let keep = c.bool("keep_ratings");
        c.done();
        let Some(number) = number else { continue };
        let c = Obj::new(e, MAP, format!("thing {number}"), p);
        let Some(thing) = adv
            .things
            .iter_mut()
            .find(|t| i64::from(t.number) == number)
            .filter(|t| !matches!(t.kind, ThingKind::Undefined | ThingKind::Unknown { .. }))
        else {
            c.err("the adventure has no thing of that number");
            continue;
        };
        let from = match kit {
            Some(k) => match lib.things.get(k) {
                Some(t) => Some(t),
                None => {
                    c.err(format!("kit: the kit has no thing {k:?}"));
                    continue;
                }
            },
            None => None,
        };
        if needs_kit(&c, from.is_some(), new_name.is_some(), keep) {
            take_thing(&c, thing, from, new_name, keep);
            report.things += 1;
        }
    }

    // Creatures, by name, every copy (5.1).
    for (i, v) in creatures.iter().enumerate() {
        let Some(e) = v.as_table() else {
            p.push(
                MAP,
                &format!("creature {}", i + 1),
                "each [[creature]] should be a table",
            );
            continue;
        };
        let c = Obj::new(e, MAP, format!("creature {}", i + 1), p);
        let named = c.need_str("named");
        let kit = c.str("kit");
        let new_name = c.str("name");
        let keep = c.bool("keep_ratings");
        c.done();
        let Some(named) = named else { continue };
        let c = Obj::new(e, MAP, format!("creature {named}"), p);
        let from = match kit {
            Some(k) => match lib.creatures.get(k) {
                Some(t) => Some(t),
                None => {
                    c.err(format!("kit: the kit has no creature {k:?}"));
                    continue;
                }
            },
            None => None,
        };
        if !needs_kit(&c, from.is_some(), new_name.is_some(), keep) {
            continue;
        }
        // Matched on the original's names, so one entry's new name is
        // never another's match.
        let matches: Vec<bool> = all_creatures(original)
            .map(|x| x.name.trim() == named.trim())
            .collect();
        let mut n = 0;
        for (cr, hit) in all_creatures_mut(&mut adv).zip(matches) {
            if hit {
                take_creature(cr, from, new_name, keep);
                n += 1;
            }
        }
        if n == 0 {
            c.err("named: no creature has that name");
        }
        report.creatures += n;
    }

    // No stock picture left anywhere (5.1, the checks).
    let stock_px: Vec<&Picture> = stock
        .keys()
        .copied()
        .chain((0..count).filter(|&n| drop[n]))
        .map(|n| &original.pictures[n])
        .filter(|pic| !pic.is_blank())
        .collect();
    for (n, pic) in adv.pictures.iter().enumerate() {
        if !pic.is_blank() && stock_px.iter().any(|s| same(s, pic)) {
            p.push(
                MAP,
                &format!("picture {n}"),
                "still has the pixels of a picture marked stock",
            );
        }
    }
    if !p.0.borrow().is_empty() {
        return None;
    }

    let mut manifest = Manifest::new(&adv, &license);
    manifest.name = name;
    manifest.byline = byline;
    for c in &lib.credits {
        if !credits.contains(c) {
            credits.push(c.clone());
        }
    }
    manifest.credits = credits;
    // `hd = false`: the kit's pixels only, so every picture smooths alike (5.1).
    let art = (hd && !places.is_empty()).then_some(Art {
        tile,
        width,
        height,
        rgba,
        places,
    });
    let bundle = Bundle {
        manifest,
        adventure: adv,
        art,
    };
    // The reader's checks, as any player's copy gets them.
    match acs_bundle::write(&bundle).and_then(|b| acs_bundle::read(&b)) {
        Ok(_) => Some((bundle, report)),
        Err(e) => {
            p.push("bundle", "", e.to_string());
            None
        }
    }
}

/// What shows each picture, the first found (5.1, a dropped picture):
/// defined things, terrain, rooms' walls, in-use creatures anywhere, and
/// the player pictures.
fn shown_by(a: &Adventure) -> BTreeMap<u16, String> {
    let mut out = BTreeMap::new();
    let mut put = |p: u16, who: String| {
        out.entry(p).or_insert(who);
    };
    for t in &a.things {
        if let Some(p) = t.kind.picture() {
            put(p, format!("thing {} ({})", t.number, t.name));
        }
    }
    for t in &a.world.terrain {
        put(t.picture, format!("terrain {} ({})", t.number, t.name));
    }
    for r in &a.regions {
        for room in r.rooms.iter().filter(|room| !room.deleted) {
            put(
                room.wall_picture,
                format!("region {} room {} ({})'s wall", r.number, room.number, room.name),
            );
        }
    }
    for c in all_creatures(a).filter(|c| c.in_use) {
        if let Some(p) = c.picture {
            put(p, format!("creature {}", c.name));
        }
    }
    for &p in &a.player_pictures {
        put(p, "player_pictures".into());
    }
    out
}

/// Whether an entry says enough: a kit entry, or a name with
/// `keep_ratings`.
fn needs_kit(c: &Obj, kit: bool, name: bool, keep: bool) -> bool {
    if !kit && !(name && keep) {
        c.err("kit: missing (a new name alone needs keep_ratings = true)");
        return false;
    }
    true
}

fn same(a: &Picture, b: &Picture) -> bool {
    a.width == b.width && a.height == b.height && a.pixels == b.pixels
}

fn take_thing(c: &Obj, t: &mut Thing, kit: Option<&Thing>, name: Option<&str>, keep: bool) {
    if let Some(k) = kit {
        t.name = k.name.clone();
    }
    if let Some(n) = name {
        t.name = n.to_string();
    }
    if let (Some(k), false) = (kit, keep) {
        use ThingKind::*;
        match (&mut t.kind, &k.kind) {
            (Treasure { carry, .. }, Treasure { carry: kc, .. })
            | (MagicItem { carry, .. }, MagicItem { carry: kc, .. }) => *carry = *kc,
            (
                MissileWeapon { carry, stats, .. },
                MissileWeapon {
                    carry: kc, stats: ks, ..
                },
            )
            | (
                MeleeWeapon { carry, stats, .. },
                MeleeWeapon {
                    carry: kc, stats: ks, ..
                },
            )
            | (
                Armor { carry, stats, .. },
                Armor {
                    carry: kc, stats: ks, ..
                },
            ) => {
                *carry = *kc;
                *stats = *ks;
            }
            (mine, theirs) if mine.type_name() != theirs.type_name() => c.err(format!(
                "kit: the thing is a {} but the kit's is a {}; take the name only with keep_ratings = true",
                mine.type_name(),
                theirs.type_name()
            )),
            // Same type, nothing rated (a portal, a space): the name only.
            _ => {}
        }
    }
    match thing_props(&t.kind, PropFlags::from_raw(&t.raw)) {
        Ok(raw) => t.raw = raw,
        Err(e) => c.err(e.to_string()),
    }
}

fn take_creature(c: &mut Creature, kit: Option<&Creature>, name: Option<&str>, keep: bool) {
    if let Some(k) = kit {
        c.name = k.name.clone();
        if !keep {
            c.constitution = k.constitution;
            c.life_force = k.life_force;
            c.strength = k.strength;
            c.dexterity = k.dexterity;
            c.speed = k.speed;
            c.wisdom = k.wisdom;
            c.power = k.power;
            c.size = k.size;
            c.dodge = k.dodge;
            c.parry = k.parry;
            c.armor_skill = k.armor_skill;
            c.melee = k.melee;
            c.missile = k.missile;
            c.magic_defense = k.magic_defense;
        }
    }
    if let Some(n) = name {
        c.name = n.to_string();
    }
}

/// Every creature the file holds, in one fixed order: masters, each
/// region's residents and random creatures, the map's random creatures,
/// players, retired players.
fn all_creatures(a: &Adventure) -> impl Iterator<Item = &Creature> {
    a.creatures
        .iter()
        .chain(
            a.regions
                .iter()
                .flat_map(|r| r.residents.iter().chain(r.random_creatures.iter())),
        )
        .chain(a.world.random_creatures.iter().map(|w| &w.creature))
        .chain(a.players.iter())
        .chain(a.retired_players.iter())
}

fn all_creatures_mut(a: &mut Adventure) -> impl Iterator<Item = &mut Creature> {
    a.creatures
        .iter_mut()
        .chain(
            a.regions
                .iter_mut()
                .flat_map(|r| r.residents.iter_mut().chain(r.random_creatures.iter_mut())),
        )
        .chain(a.world.random_creatures.iter_mut().map(|w| &mut w.creature))
        .chain(a.players.iter_mut())
        .chain(a.retired_players.iter_mut())
}
