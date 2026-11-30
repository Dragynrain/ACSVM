// SPDX-License-Identifier: GPL-3.0-or-later

//! `acs remake` (docs/sharing.md 5.1) on a synthetic original and a kit
//! written here: stock pictures, names and ratings swapped, the author's
//! kept, and every way a map can leave stock behind refused.

#[path = "../../acs-core/tests/common/mod.rs"]
mod common;

use acs_build::remake::remake;
use acs_build::{classic_pixels, library, Folder};
use acs_core::encode::{thing_props, PropFlags};
use acs_core::graphics::Picture;
use acs_core::model::{Adventure, Carry, MagicDefense, Possession, Thing, ThingKind, WeaponStats};
use acs_core::{decode, Platform, Profile};
use common::{creature_record, Fixture, RegionSpec, RoomSpec};
use std::path::Path;

const TILE: u32 = 16;

/// Two tiles side by side: red-and-white stripes, then blue-and-black.
fn atlas() -> (Vec<u8>, [Vec<u8>; 2]) {
    let tiles = [
        [[200u8, 40, 40, 255], [250, 250, 250, 255]],
        [[0, 40, 160, 255], [0, 0, 0, 255]],
    ];
    let one = |t: usize| -> Vec<u8> {
        (0..TILE * TILE)
            .flat_map(|i| tiles[t][((i / TILE) / 4 % 2) as usize])
            .collect()
    };
    let (a, b) = (one(0), one(1));
    let mut rgba = Vec::new();
    for y in 0..TILE as usize {
        let row = y * TILE as usize * 4..(y + 1) * TILE as usize * 4;
        rgba.extend_from_slice(&a[row.clone()]);
        rgba.extend_from_slice(&b[row]);
    }
    let mut png_bytes = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png_bytes, TILE * 2, TILE);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&rgba).unwrap();
    }
    (png_bytes, [a, b])
}

const KIT_TOML: &str = r#"
name = "Test"
license = "CC BY-SA 4.0"
credits = ["Test kit art: us"]
atlas = "atlas.png"
tile = 16

[pictures]
stone_wall = 0
bones = 1
"#;

const KIT_THINGS: &str = r#"
[[thing]]
key = "iron_sword"
name = "IRON SWORD"
type = "melee_weapon"
picture = "bones"
weight = 6
value = 30
power = 7
attack = 5
break = 2

[[thing]]
key = "old_coin"
name = "OLD COIN"
type = "treasure"
picture = "bones"
weight = 1
value = 9
"#;

const KIT_CREATURES: &str = r#"
[[creature]]
key = "skeleton"
name = "RATTLEBONES"
picture = "bones"
constitution = 14
strength = 11
dexterity = 9
speed = 4
wisdom = 3
size = 10
dodge = 12
parry = 8
melee = 30
magic_defense = "non_magic_half"
"#;

fn kit() -> Folder {
    Folder::default()
        .with("kit.toml", KIT_TOML)
        .with("things.toml", KIT_THINGS)
        .with("creatures.toml", KIT_CREATURES)
        .with_bytes("atlas.png", atlas().0)
}

fn stripes(colour: u8) -> Picture {
    Picture {
        width: 16,
        height: 16,
        pixel_aspect: 1,
        pixels: (0..256).map(|i| if i % 3 == 0 { colour } else { 0 }).collect(),
    }
}

/// An original: picture 1 stock, 2 the author's, the rest blank; thing 1
/// a stock sword; creature 1 and a resident copy of it named SKELETON.
fn original() -> Adventure {
    let mut f = Fixture::new(Platform::Pc);
    f.header("THE CRYPT", "BY AN AUTHOR", "");
    f.creature(1, "SKELETON", 0, creature_record(20, 0, 1));
    f.region(RegionSpec {
        name: "CRYPT",
        rooms: vec![RoomSpec {
            name: "HALL",
            w: 6,
            h: 5,
            ..Default::default()
        }],
        residents: vec![(0, "SKELETON", creature_record(20, 0, 1))],
        ..Default::default()
    });
    let mut adv = decode(&f.build()).expect("decodes").adventure;
    adv.pictures[1] = stripes(1);
    adv.pictures[2] = stripes(2);
    let r = &mut adv.regions[0].residents[0];
    (r.x, r.y, r.room) = (2, 2, 0);
    let kind = ThingKind::MeleeWeapon {
        picture: 1,
        disappears_after_use: false,
        carry: Carry { weight: 3, value: 5 },
        stats: WeaponStats {
            power: 2,
            range: None,
            break_chance: 0,
            attack_adjustment: 0,
            usable_by_anyone: false,
            magic: false,
        },
    };
    adv.things[0] = Thing {
        number: 1,
        name: "SWORD".into(),
        acs_may_add: 0,
        raw: thing_props(&kind, PropFlags::default()).unwrap(),
        kind,
        blocked_message: None,
        spell_message: None,
    };
    adv.creatures[0].possessions = vec![Possession { thing: 1, count: 1 }];
    adv
}

const MAP: &str = r#"
license = "CC BY-SA 4.0"
byline = "An Author"
credits = ["Story: An Author"]
own = [2]

[stock]
1 = "bones"

[[thing]]
number = 1
kit = "iron_sword"

[[creature]]
named = "SKELETON"
kit = "skeleton"
"#;

fn problems(adv: &Adventure, map: &str) -> Vec<String> {
    match remake(adv, map, &kit()) {
        Ok(_) => Vec::new(),
        Err(p) => p.iter().map(ToString::to_string).collect(),
    }
}

fn has(p: &[String], needle: &str) {
    assert!(p.iter().any(|s| s.contains(needle)), "no {needle:?} in {p:#?}");
}

#[test]
fn stock_is_swapped_and_the_authors_work_kept() {
    let adv = original();
    let (b, report) = remake(&adv, MAP, &kit()).expect("remakes");
    let a = &b.adventure;
    assert_eq!(a.profile, Profile::Extended);
    assert_eq!(a.limits, adv.limits, "the original's caps stay");
    // The stock picture is the kit's, Classic pixels and HD art both.
    let palette = &adv.palette;
    assert_eq!(
        a.pictures[1],
        classic_pixels(&atlas().1[1], TILE as usize, palette)
    );
    let art = b.art.as_ref().expect("art");
    assert_eq!(art.picture(1).unwrap(), atlas().1[1]);
    assert_eq!(art.places.len(), 1, "own pictures get no HD art");
    assert_eq!(a.pictures[2], adv.pictures[2]);
    // The thing: the kit's name and ratings, the author's picture number.
    let t = &a.things[0];
    assert_eq!(t.name, "IRON SWORD");
    let ThingKind::MeleeWeapon {
        picture,
        carry,
        stats,
        ..
    } = &t.kind
    else {
        panic!("{t:?}")
    };
    assert_eq!((*picture, carry.weight, carry.value), (1, 6, 30));
    assert_eq!(
        (stats.power, stats.attack_adjustment, stats.break_chance),
        (7, 5, 2)
    );
    assert_eq!(t.raw, thing_props(&t.kind, PropFlags::from_raw(&t.raw)).unwrap());
    // The creature and its resident copy: the kit's name and ratings;
    // picture, possessions and place the author's.
    for c in [&a.creatures[0], &a.regions[0].residents[0]] {
        assert_eq!(c.name, "RATTLEBONES");
        assert_eq!((c.constitution, c.melee, c.size), (14, 30, 10));
        assert_eq!(c.magic_defense, MagicDefense::from_code(1));
        assert_eq!(c.picture, Some(1));
    }
    assert_eq!(a.creatures[0].possessions, adv.creatures[0].possessions);
    assert_eq!((a.regions[0].residents[0].x, a.regions[0].residents[0].y), (2, 2));
    // The rest as it was.
    assert_eq!(a.regions[0].rooms, adv.regions[0].rooms);
    assert_eq!(a.name, adv.name);
    // The manifest.
    assert_eq!(b.manifest.byline, "An Author");
    assert_eq!(b.manifest.license, "CC BY-SA 4.0");
    assert_eq!(b.manifest.credits, ["Story: An Author", "Test kit art: us"]);
    assert_eq!(
        report,
        acs_build::remake::Report {
            pictures: 1,
            own: 1,
            dropped: 0,
            things: 1,
            creatures: 2
        }
    );
    // It loads as any bundle does.
    let read = acs_bundle::read(&acs_bundle::write(&b).unwrap()).expect("reads");
    assert_eq!(read.adventure, b.adventure);
}

#[test]
fn hd_false_gives_stock_its_pixels_only() {
    let adv = original();
    let map = format!("hd = false\n{MAP}");
    let (b, report) = remake(&adv, &map, &kit()).expect("remakes");
    assert!(b.art.is_none(), "no HD art at all");
    assert_eq!(
        b.adventure.pictures[1],
        classic_pixels(&atlas().1[1], TILE as usize, &adv.palette),
        "the stock picture still takes the kit's pixels"
    );
    assert_eq!(report.pictures, 1);
    let p = problems(&adv, &format!("hd = 1\n{MAP}"));
    has(&p, "hd: should be true or false");
}

#[test]
fn every_picture_is_accounted_for() {
    let adv = original();
    let p = problems(&adv, &MAP.replace("own = [2]", "own = []"));
    has(&p, "picture 2: in none of own, drop and stock");
    let p = problems(&adv, &MAP.replace("own = [2]", "own = [1, 2]"));
    has(&p, "picture 1: in more than one list: own, stock");
    let p = problems(&adv, &MAP.replace("own = [2]", "own = [2, 400]"));
    has(&p, "own: 400 is not a picture number");
}

#[test]
fn a_gap_in_the_kit_stops_the_remake_and_is_named() {
    let adv = original();
    let p = problems(&adv, &MAP.replace("1 = \"bones\"", "1 = \"\""));
    has(&p, "map.toml: [stock] 1: stock, and no kit picture for it yet");
    let p = problems(&adv, &MAP.replace("1 = \"bones\"", "1 = \"dragon\""));
    has(&p, "the kit has no picture \"dragon\"");
}

#[test]
fn a_copy_of_a_stock_picture_is_caught() {
    let mut adv = original();
    // The author's "own" picture 2 is the stock picture again.
    adv.pictures[2] = adv.pictures[1].clone();
    let p = problems(&adv, MAP);
    has(&p, "picture 2: still has the pixels of a picture marked stock");
}

#[test]
fn things_and_creatures_are_checked() {
    let adv = original();
    let p = problems(&adv, &MAP.replace("kit = \"iron_sword\"", "kit = \"old_coin\""));
    has(
        &p,
        "thing 1: kit: the thing is a melee weapon but the kit's is a treasure",
    );
    let p = problems(&adv, &MAP.replace("number = 1", "number = 50"));
    has(&p, "thing 50: the adventure has no thing of that number");
    let p = problems(&adv, &MAP.replace("named = \"SKELETON\"", "named = \"GHOUL\""));
    has(&p, "creature GHOUL: named: no creature has that name");
    let p = problems(&adv, &MAP.replace("kit = \"skeleton\"", "name = \"BONES\""));
    has(&p, "kit: missing (a new name alone needs keep_ratings = true)");
    let p = problems(&adv, &format!("{MAP}\ncolour = 3\n"));
    has(&p, "colour: not a field here");
}

#[test]
fn a_name_only_keeps_the_ratings() {
    let adv = original();
    let map = MAP.replace("kit = \"skeleton\"", "name = \"BONE GUARD\"\nkeep_ratings = true");
    let (b, _) = remake(&adv, &map, &kit()).expect("remakes");
    let c = &b.adventure.creatures[0];
    assert_eq!(c.name, "BONE GUARD");
    assert_eq!(c.constitution, adv.creatures[0].constitution);
}

#[test]
fn an_extended_adventure_is_refused() {
    let mut adv = original();
    adv.profile = Profile::Extended;
    has(&problems(&adv, MAP), "Extended already");
}

#[test]
fn the_fantasy_kit_reads_whole() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kits/fantasy");
    let lib = library(&Folder::read(&dir).expect("kits/fantasy")).expect("no problems");
    assert_eq!(lib.tile, 64);
    assert_eq!((lib.things.len(), lib.creatures.len()), (169, 52));
    assert!(lib.pictures.contains_key("skeleton"));
    assert!(!lib.credits.is_empty());
}

#[test]
fn a_picture_nothing_shows_can_be_dropped() {
    let mut adv = original();
    adv.pictures[3] = stripes(3);
    let p = problems(&adv, MAP);
    has(&p, "picture 3: in none of own, drop and stock");
    let (b, report) = remake(
        &adv,
        &MAP.replace(
            "own = [2]",
            "own = [2]
drop = [3]",
        ),
        &kit(),
    )
    .expect("remakes");
    assert!(b.adventure.pictures[3].is_blank());
    assert_eq!(report.dropped, 1);
    assert!(!b.art.unwrap().places.contains_key(&3));
    // A picture something shows can't be dropped: the thing, then the
    // creature, are named.
    let map = MAP
        .replace(
            "own = [2]",
            "own = [2]
drop = [1]",
        )
        .replace("1 = \"bones\"", "");
    let p = problems(&adv, &map);
    has(&p, "picture 1: dropped, but thing 1 (SWORD) shows it");
}
