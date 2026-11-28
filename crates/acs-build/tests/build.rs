// SPDX-License-Identifier: GPL-3.0-or-later

//! `acs build` (docs/content.md 3) on a small adventure written here:
//! it builds, its bundle loads, the engine plays it, and broken sources
//! are reported by file.

use acs_build::{build, Folder};
use acs_core::model::{Destination, SpellActionKind, ThingKind};
use acs_engine::{Command, Dir, Game, Location, PlayerSetup, Rules};

/// An atlas of eight 16 px tiles, four across, each one flat colour.
fn atlas() -> Vec<u8> {
    let colours: [[u8; 4]; 8] = [
        [200, 180, 120, 255],
        [120, 80, 40, 255],
        [220, 220, 230, 255],
        [250, 210, 0, 255],
        [90, 60, 30, 255],
        [200, 40, 40, 255],
        [0, 40, 120, 255],
        [0, 0, 0, 0],
    ];
    let (w, h) = (64u32, 32u32);
    let mut rgba = Vec::new();
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&colours[((y / 16) * 4 + x / 16) as usize]);
        }
    }
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&rgba).unwrap();
    }
    out
}

const ADVENTURE: &str = r##"
name = "THE COVE"
byline = "TEST"
intro = "A SMALL COVE."
palette = ["black", "brown", "light gray", "yellow"]
classes = ["PIRATE"]

[gold]
picture = "gold"

[area_door]
picture = "door"

[floor]
picture = "sand"
wall = "plank"
"##;

const PICTURES: &str = r##"
atlas = "art/atlas.png"
tile = 16

[pictures]
sand = 0
plank = 1
cutlass = 2
gold = 3
door = 4
harrow = 5
sea = 6
clear = 7
"##;

const THINGS: &str = r##"
[[thing]]
key = "cutlass"
name = "CUTLASS"
type = "melee_weapon"
picture = "cutlass"
weight = 4
value = 30
power = 6
attack = 10

[[thing]]
key = "tonic"
name = "TONIC"
type = "magic_item"
picture = "gold"
weight = 1
value = 400
once = true
on_use = true
spell = { action = "change_life_force", by = 5, temporary = true }
spell_message = "drink"

[[thing]]
key = "door"
name = "DOOR"
type = "portal"
picture = "door"
two_way = true

[[thing]]
key = "gate"
name = "GATE"
type = "portal"
picture = "door"
access = { owners_of = "cutlass" }
blocked = "locked"

[[thing]]
key = "trader"
name = "TRADER"
type = "store"
picture = "plank"
"##;

const CREATURES: &str = r##"
[[creature]]
key = "harrow"
name = "MEG HARROW"
class = "PIRATE"
picture = "harrow"
constitution = 30
strength = 14
speed = 8
wisdom = 12
melee = 40
alignment = "friend"
weapon = "cutlass"
carries = [{ thing = "cutlass" }]
"##;

const MESSAGES: &str = r##"
[long]
welcome = "WELCOME TO THE COVE."

[short]
locked = "THE GATE IS SHUT."
drink = "YOU FEEL BETTER."
"##;

const WORLD: &str = r##"
name = "THE SEA"
start = [1, 1]
map = """
~~~~~
~..P~
~~~~~
"""

[legend]
"~" = "sea"
"." = "beach"
"P" = "cove"

[[terrain]]
key = "sea"
name = "SEA"
picture = "sea"
pass = "impassable"

[[terrain]]
key = "beach"
name = "BEACH"
picture = "sand"
pass = "open"

[[terrain]]
key = "cove"
name = "COVE"
picture = "door"
pass = "open"
door = true

[[door]]
at = [3, 1]
to = "cove.beach"
square = [1, 1]

[[encounter]]
creature = "harrow"
terrain = "beach"
chance = 0
"##;

const COVE: &str = r##"
key = "cove"
name = "THE COVE"
store = [{ thing = "tonic", count = 2 }]
random = ["harrow"]

[[room]]
key = "beach"
name = "BEACH"
at = [0, 0]
random = { creature = "harrow", chance = 0 }
map = """
#####
#.c.D
#.$.#
##E##
"""

[room.legend]
"#" = "wall"
"." = "floor"
"c" = "cutlass"
"$" = { gold = 50 }
"D" = { thing = "door", to = "cove.hut" }
"E" = { thing = "door", to = "map", square = [2, 1] }

[[room]]
key = "hut"
name = "HUT"
at = [4, 0]
map = """
#####
D.H.#
#.s.#
#####
"""

[room.legend]
"#" = "wall"
"." = "floor"
"D" = { thing = "door", to = "cove.beach" }
"H" = { creature = "harrow" }
"s" = "trader"
"##;

fn folder() -> Folder {
    Folder::default()
        .with("adventure.toml", ADVENTURE)
        .with("pictures.toml", PICTURES)
        .with("things.toml", THINGS)
        .with("creatures.toml", CREATURES)
        .with("messages.toml", MESSAGES)
        .with("world.toml", WORLD)
        .with("regions/01-cove.toml", COVE)
        .with_bytes("art/atlas.png", atlas())
}

fn built() -> acs_bundle::Bundle {
    build(&folder()).unwrap_or_else(|p| {
        panic!(
            "{}",
            p.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
        )
    })
}

#[test]
fn the_cove_builds_with_the_numbers_the_rules_assume() {
    let b = built();
    let a = &b.adventure;
    assert_eq!(a.name, "THE COVE");
    assert_eq!(a.things.len(), 128);
    let thing = |n: u16| &a.things[n as usize - 1];
    // Carriables from 1, fixtures from 83, the built-ins in their places.
    assert_eq!(thing(1).name, "CUTLASS");
    assert_eq!(thing(2).name, "TONIC");
    assert_eq!(thing(83).name, "DOOR");
    assert_eq!(thing(84).name, "GATE");
    assert_eq!(thing(85).name, "TRADER");
    assert!(matches!(thing(81).kind, ThingKind::Treasure { .. }));
    assert!(matches!(thing(82).kind, ThingKind::Portal { two_way: true, .. }));
    assert!(matches!(thing(127).kind, ThingKind::RoomFloor { picture: 1 }));
    assert!(matches!(thing(128).kind, ThingKind::RoomFloor { picture: 2 }));
    assert!(matches!(thing(3).kind, ThingKind::Undefined));
    match &thing(2).kind {
        ThingKind::MagicItem { action, on_use, .. } => {
            assert_eq!(action.kind, SpellActionKind::ChangeLifeForce);
            assert_eq!(action.parameter, 5 | 0x40);
            assert!(*on_use);
        }
        k => panic!("{k:?}"),
    }
    assert_eq!(thing(2).spell_message.as_ref().unwrap().slot, 2);
    assert_eq!(thing(84).blocked_message.as_ref().unwrap().slot, 1);

    // Pictures: the blank one, then the list; Classic pixels from the art.
    assert_eq!(a.pictures.len(), 9);
    assert!(a.pictures[0].is_blank());
    assert!(
        a.pictures[4].pixels.iter().all(|&p| p == 3),
        "gold is nearest yellow"
    );
    assert!(
        a.pictures[8].pixels.iter().all(|&p| p == 0),
        "transparent is colour 0"
    );
    let art = b.art.as_ref().unwrap();
    assert_eq!(art.places.get(&3), Some(&2));

    // Doors: through the shared wall both ways; to the map; the map door.
    let r = &a.regions[0];
    let door_to = |room: usize, x: u8, y: u8| {
        r.rooms[room]
            .items
            .iter()
            .find(|i| i.x == x && i.y == y)
            .and_then(|i| i.destination)
    };
    assert_eq!(
        door_to(0, 4, 1),
        Some(Destination::Room {
            region: 1,
            room: 1,
            x: 1,
            y: 1
        })
    );
    assert_eq!(
        door_to(1, 0, 1),
        Some(Destination::Room {
            region: 1,
            room: 0,
            x: 3,
            y: 1
        })
    );
    assert_eq!(door_to(0, 2, 3), Some(Destination::WorldMap { x: 2, y: 1 }));
    assert_eq!(r.portal_table, vec![[0, 0], [0x11, 0x11], [0, 32], [0x10, 0x31]]);
    assert_eq!(
        a.world.exit_points[0],
        Some(acs_core::model::MapPoint { x: 2, y: 1 })
    );
    assert_eq!(a.world.tiles[1], vec![0, 1, 1, 12, 0]);
    assert_eq!(a.world.terrain.len(), 13);

    // Gold, the resident, the store, the room's random creature.
    // A carriable is placed with 1, so a take gives one (inventory 2.7).
    let cutlass = r.rooms[0].items.iter().find(|i| i.thing == 1).unwrap();
    assert_eq!(cutlass.parameter, 1);
    let gold = r.rooms[0].items.iter().find(|i| i.thing == 81).unwrap();
    assert_eq!(gold.gold, Some(50));
    let harrow = &r.residents[0];
    assert!(harrow.in_use);
    assert_eq!((harrow.x, harrow.y, harrow.region, harrow.room), (2, 1, 1, 1));
    assert_eq!(harrow.weapon, 1);
    assert_eq!(r.residents.len(), 16);
    assert!(!r.residents[1].in_use);
    assert_eq!(r.store[0].thing, 2);
    assert_eq!(a.creatures[0].class, Some(0));
    assert_eq!(a.world.random_creatures[0].creature.name, "MEG HARROW");
    assert!(acs_core::limits::check(a).is_empty());
}

#[test]
fn the_bundle_loads_and_is_the_same_every_time() {
    let b = built();
    let bytes = acs_bundle::write(&b).unwrap();
    let back = acs_bundle::read(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.adventure, b.adventure);
    assert_eq!(acs_bundle::write(&built()).unwrap(), bytes);
}

#[test]
fn the_engine_plays_it() {
    let a = built().adventure;
    let (mut g, _) = Game::new(
        a,
        7,
        Rules::default(),
        PlayerSetup {
            speed: 15,
            ..Default::default()
        },
    );
    // From the beach onto the cove: the map door into the beach room.
    g.place(0, Location::World { x: 2, y: 1 });
    g.apply(Command::Move { dir: Dir::E });
    assert_eq!(
        g.players()[0].at,
        Location::Room {
            region: 1,
            room: 0,
            x: 1,
            y: 1
        }
    );
    // Through the shared wall into the hut.
    g.place(
        0,
        Location::Room {
            region: 1,
            room: 0,
            x: 3,
            y: 1,
        },
    );
    g.apply(Command::Move { dir: Dir::E });
    assert_eq!(
        g.players()[0].at,
        Location::Room {
            region: 1,
            room: 1,
            x: 1,
            y: 1
        }
    );
}

fn problems(f: Folder) -> Vec<String> {
    match build(&f) {
        Ok(_) => panic!("built"),
        Err(p) => p.iter().map(ToString::to_string).collect(),
    }
}

fn has(p: &[String], needle: &str) {
    assert!(p.iter().any(|m| m.contains(needle)), "no {needle:?} in {p:#?}");
}

#[test]
fn problems_name_their_file_and_place() {
    let f = folder().with(
        "things.toml",
        &THINGS
            .replace("picture = \"cutlass\"", "picture = \"cutlas\"")
            .replace("attack = 10", "attack = 10\nwings = true"),
    );
    let p = problems(f);
    has(&p, "things.toml: thing cutlass: picture: no picture \"cutlas\"");
    has(&p, "things.toml: thing cutlass: wings: not a field here");
}

#[test]
fn walls_doors_and_terrain_are_checked() {
    let p = problems(folder().with("regions/01-cove.toml", &COVE.replace("#.c.D", "c...D")));
    has(&p, "cutlass can't stand in a wall");
    let p = problems(folder().with("world.toml", &WORLD.replace("~..P~", "~.PP~")));
    has(&p, "door terrain at [2, 1] has no [[door]]");
    let p = problems(folder().with(
        "regions/01-cove.toml",
        &COVE.replace(
            "\"D\" = { thing = \"door\", to = \"cove.hut\" }",
            "\"D\" = { thing = \"door\", to = \"cove.cellar\" }",
        ),
    ));
    has(&p, "no room \"cove.cellar\"");
}

#[test]
fn at_most_eight_encounters() {
    // Encounters 1.1, 2.6: eight records fill the area's copy squares.
    let one = "
[[encounter]]
creature = \"harrow\"
terrain = \"beach\"
chance = 0
";
    let eight = format!("{WORLD}{}", one.repeat(7));
    let b = build(&folder().with("world.toml", &eight)).expect("8 build");
    assert_eq!(b.adventure.world.random_creatures.len(), 8);
    let nine = format!("{eight}{one}");
    let p = problems(folder().with("world.toml", &nine));
    has(&p, "world.toml: encounter: 9 listed, at most 8 (encounters 1.1)");
    assert!(!p.iter().any(|m| m.contains("limits")), "{p:#?}");
}

#[test]
fn creatures_must_carry_what_they_ready() {
    let p = problems(folder().with(
        "creatures.toml",
        &CREATURES.replace("carries = [{ thing = \"cutlass\" }]", ""),
    ));
    has(&p, "weapon: cutlass must also be carried");
}

#[test]
fn missing_files_are_reported() {
    let mut f = folder();
    f.files.remove("world.toml");
    has(&problems(f), "world.toml: missing");
}

/// Content 3.2, winning 4: `[[ending]]` names a placed trigger holding a
/// spell, and the bundle lists the endings feature.
#[test]
fn endings_name_a_placed_trigger_with_a_spell() {
    let bell = "\n[[thing]]\nkey = \"bell\"\nname = \"BELL\"\ntype = \"space\"\npicture = \"sand\"\naccess = { spell = { action = \"play_music\", music = 11 } }\n";
    let hut = COVE
        .replace("#.s.#", "#bs.#")
        .replace("\"s\" = \"trader\"", "\"s\" = \"trader\"\n\"b\" = \"bell\"");
    let with = |ending: &str| {
        folder()
            .with("things.toml", &format!("{THINGS}{bell}"))
            .with("regions/01-cove.toml", &hut)
            .with("adventure.toml", &format!("{ADVENTURE}\n{ending}"))
    };
    let ok = "[[ending]]\ntrigger = \"bell\"\nroom = \"cove.hut\"\nmessage = \"welcome\"\n";
    let b = build(&with(ok)).expect("builds");
    assert_eq!(b.adventure.endings.len(), 1);
    let e = b.adventure.endings[0];
    assert_eq!((e.region, e.room, e.message), (1, 1, 1));
    assert_eq!(b.manifest.features, ["endings"]);
    let p = problems(with(&ok.replace("cove.hut", "cove.beach")));
    has(&p, "is not placed in cove.beach");
    let p = problems(with(&ok.replace("\"bell\"", "\"door\"")));
    has(&p, "holds no spell");
    let p = problems(with(&ok.replace("\"bell\"", "\"cutlass\"")));
    has(&p, "is not a space");
    let p = problems(with(&ok.replace("\"welcome\"", "\"nope\"")));
    has(&p, "no long message");
}

/// content.md 3.1: a top-level table other than the file's own list is
/// an unknown field, not an empty list.
#[test]
fn a_misspelt_list_is_reported() {
    let p = problems(folder().with(
        "creatures.toml",
        &CREATURES.replace("[[creature]]", "[[creture]]"),
    ));
    has(&p, "creatures.toml: creture: not a field here");
}

/// Counts are refused past Extended's before anything is numbered (no
/// u16 overflow).
#[test]
fn counts_past_extended_are_refused() {
    let many = "[[thing]]\nkey = \"x\"\nname = \"X\"\ntype = \"treasure\"\npicture = \"gold\"\n".repeat(1025);
    has(
        &problems(folder().with("things.toml", &many)),
        "1025 things; at most 1024",
    );
    let many = "[[creature]]\nkey = \"x\"\nname = \"X\"\npicture = \"gold\"\n".repeat(1025);
    has(
        &problems(folder().with("creatures.toml", &many)),
        "1025 creatures; at most 1024",
    );
    let mut long = String::from("[long]\n");
    for i in 0..4097 {
        long.push_str(&format!("m{i} = \"M\"\n"));
    }
    has(
        &problems(folder().with("messages.toml", &long)),
        "4097 long messages; at most 4096",
    );
    let random = format!("random = [{}]", vec!["\"harrow\""; 33].join(", "));
    has(
        &problems(folder().with(
            "regions/01-cove.toml",
            &COVE.replace("random = [\"harrow\"]", &random),
        )),
        "random: 33 creatures; at most 32",
    );
}

/// Stores 2.1 and 6: carriable things other than magic spells, each once.
#[test]
fn stores_refuse_spells_and_lines_twice() {
    let spell = "\n[[thing]]\nkey = \"chant\"\nname = \"CHANT\"\ntype = \"magic_spell\"\nspell = { action = \"nothing\" }\n";
    let f = folder().with("things.toml", &format!("{THINGS}{spell}")).with(
        "regions/01-cove.toml",
        &COVE.replace("{ thing = \"tonic\", count = 2 }", "{ thing = \"chant\" }"),
    );
    has(&problems(f), "a magic spell can't be stocked");
    let f = folder().with(
        "regions/01-cove.toml",
        &COVE.replace(
            "{ thing = \"tonic\", count = 2 }",
            "{ thing = \"tonic\" }, { thing = \"tonic\" }",
        ),
    );
    has(&problems(f), "store 2: thing listed twice");
}

/// One creature to a square (content 3.9).
#[test]
fn one_resident_to_a_square() {
    let two = COVE.replace(
        "\"H\" = { creature = \"harrow\" }",
        "\"H\" = [{ creature = \"harrow\" }, { creature = \"harrow\" }]",
    );
    has(
        &problems(folder().with("regions/01-cove.toml", &two)),
        "two creatures on one square",
    );
    let inside = COVE.replace(
        "\"H\" = { creature = \"harrow\" }",
        "\"H\" = { creature = \"harrow\", things = [{ creature = \"harrow\" }] }",
    );
    has(
        &problems(folder().with("regions/01-cove.toml", &inside)),
        "a creature in a resident's things",
    );
    // One in a list, over things, is fine.
    let one = COVE.replace(
        "\"H\" = { creature = \"harrow\" }",
        "\"H\" = [{ creature = \"harrow\" }, \"cutlass\"]",
    );
    assert!(build(&folder().with("regions/01-cove.toml", &one)).is_ok());
}

/// Winning 4: a space whose access spell does nothing can't end the game.
#[test]
fn an_ending_trigger_needs_a_spell_that_does_something() {
    let bell = "\n[[thing]]\nkey = \"bell\"\nname = \"BELL\"\ntype = \"space\"\npicture = \"sand\"\naccess = { spell = { action = \"nothing\" } }\n";
    let hut = COVE
        .replace("#.s.#", "#bs.#")
        .replace("\"s\" = \"trader\"", "\"s\" = \"trader\"\n\"b\" = \"bell\"");
    let f = folder()
        .with("things.toml", &format!("{THINGS}{bell}"))
        .with("regions/01-cove.toml", &hut)
        .with(
            "adventure.toml",
            &format!(
                "{ADVENTURE}\n[[ending]]\ntrigger = \"bell\"\nroom = \"cove.hut\"\nmessage = \"welcome\"\n"
            ),
        );
    has(&problems(f), "holds no spell");
}

/// The world (content 3.8): a terrain's spell is a magic spell's or magic
/// item's; legend keys are one character naming a terrain; numbering.
#[test]
fn world_terrain_and_legend_are_checked() {
    let w = WORLD.replace(
        "key = \"beach\"\nname = \"BEACH\"\npicture = \"sand\"\npass = \"open\"",
        "key = \"beach\"\nname = \"BEACH\"\npicture = \"sand\"\npass = { spell = \"cutlass\" }",
    );
    has(
        &problems(folder().with("world.toml", &w)),
        "\"cutlass\" is not a magic spell or magic item",
    );
    let w = WORLD.replace("\"~\" = \"sea\"", "\"~\" = \"sea\"\n\"~~\" = \"sea\"");
    has(
        &problems(folder().with("world.toml", &w)),
        "\"~~\" should be one character",
    );
    let w = WORLD.replace("\"~\" = \"sea\"", "\"~\" = 3");
    let p = problems(folder().with("world.toml", &w));
    has(&p, "\"~\": should be a terrain key");
    assert!(!p.iter().any(|m| m.contains("isn't in the legend")), "{p:#?}");
    let mut w = WORLD.to_string();
    for i in 0..11 {
        w.push_str(&format!(
            "\n[[terrain]]\nkey = \"t{i}\"\nname = \"T\"\npicture = \"sea\"\npass = \"open\"\n"
        ));
    }
    has(
        &problems(folder().with("world.toml", &w)),
        "more than 12 ordinary terrains",
    );
}

/// content.md 3.1, 3.9: region keys are unique; every room has its `at`.
#[test]
fn regions_and_rooms_are_placed_once() {
    let f = folder().with(
        "regions/02-again.toml",
        "key = \"cove\"\nname = \"AGAIN\"\n[[room]]\nkey = \"pit\"\nname = \"PIT\"\nat = [0, 0]\nmap = \"\"\"\n###\n#.#\n###\n\"\"\"\n[room.legend]\n\"#\" = \"wall\"\n\".\" = \"floor\"\n",
    );
    has(
        &problems(f),
        "regions/02-again.toml: key: \"cove\" is another region's too",
    );
    let p = problems(folder().with("regions/01-cove.toml", &COVE.replace("at = [4, 0]\n", "")));
    has(&p, "room cove.hut: at: missing");
    let p = problems(folder().with("regions/01-cove.toml", &COVE.replace("at = [4, 0]", "at = [4]")));
    has(&p, "room cove.hut: at: should be [x, y]");
}

/// content.md 3.2: classes and random lists hold names, each class once;
/// `[limits]` raises caps, never lowers them.
#[test]
fn classes_random_lists_and_limits_are_checked() {
    let a = ADVENTURE.replace("classes = [\"PIRATE\"]", "classes = [\"PIRATE\", 3, \"PIRATE\"]");
    let p = problems(folder().with("adventure.toml", &a));
    has(&p, "classes: should be a list of class names");
    has(&p, "classes: \"PIRATE\" listed twice");
    let p = problems(folder().with(
        "regions/01-cove.toml",
        &COVE.replace("random = [\"harrow\"]", "random = [\"harrow\", 7]"),
    ));
    has(&p, "random: should be a list of creature keys");
    let a = ADVENTURE.replace("[gold]", "[limits]\npictures = 8\n\n[gold]");
    has(
        &problems(folder().with("adventure.toml", &a)),
        "pictures: 8 is outside 110..1024",
    );
}

/// content.md 3.9: a custom space's parameter takes the form its choice
/// names.
#[test]
fn a_custom_spaces_parameter_matches_its_choice() {
    let mat = "\n[[thing]]\nkey = \"mat\"\nname = \"MAT\"\ntype = \"custom_space\"\npicture = \"sand\"\ntrigger = \"dropped_here\"\nchoice = \"CHOICE\"\nspell = { action = \"give\", thing = \"cutlass\" }\n";
    let with = |choice: &str, param: &str| {
        folder()
            .with(
                "things.toml",
                &format!("{THINGS}{}", mat.replace("CHOICE", choice)),
            )
            .with(
                "regions/01-cove.toml",
                &COVE.replace("#.s.#", "#ms.#").replace(
                    "\"s\" = \"trader\"",
                    &format!("\"s\" = \"trader\"\n\"m\" = {{ thing = \"mat\", parameter = {param} }}"),
                ),
            )
    };
    has(&problems(with("thing", "4")), "mat's choice is thing");
    has(
        &problems(with("spell_parameter", "{ thing = \"cutlass\" }")),
        "mat's choice is spell_parameter",
    );
    assert!(build(&with("thing", "{ thing = \"cutlass\" }")).is_ok());
    assert!(build(&with("spell_parameter", "4")).is_ok());
}

/// A tiny 512 px atlas, every key on its one place: the bundle's atlas
/// would pass the reader's DECODED_MAX, so the build refuses it before
/// laying it out (content.md 3.3).
#[test]
fn an_atlas_past_the_readers_cap_is_refused() {
    let mut png_bytes = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png_bytes, 512, 512);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&vec![0; 512 * 512 * 4])
            .unwrap();
    }
    let mut list = String::from("atlas = \"art/big.png\"\ntile = 512\n\n[pictures]\n");
    for k in [
        "sand", "plank", "cutlass", "gold", "door", "harrow", "sea", "clear",
    ] {
        list.push_str(&format!("{k} = 0\n"));
    }
    for i in 0..249 {
        list.push_str(&format!("p{i} = 0\n"));
    }
    let a = ADVENTURE.replace("[gold]", "[limits]\npictures = 1024\n\n[gold]");
    let f = folder()
        .with("adventure.toml", &a)
        .with("pictures.toml", &list)
        .with_bytes("art/big.png", png_bytes);
    has(&problems(f), "257 pictures at tile 512 make a 8192 x 8704 atlas");
}
