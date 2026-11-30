// SPDX-License-Identifier: GPL-3.0-or-later

//! Starter kits (docs/content.md 4): an adventure takes only the kit
//! entries it names, can replace one, and the pirate kit builds whole.

use acs_build::{build, Folder};
use acs_core::model::{Access, ThingKind};
use acs_engine::{Command, Dir, Game, Location, PlayerSetup, Rules};
use std::path::Path;

fn kit() -> Folder {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kits/pirates");
    Folder::read(&dir).expect("kits/pirates")
}

/// Every key in a kit file's `[[thing]]` or `[[creature]]` tables, and
/// every picture in kit.toml.
fn kit_keys(k: &Folder) -> Vec<String> {
    let mut out = Vec::new();
    for (file, list) in [("things.toml", "thing"), ("creatures.toml", "creature")] {
        let t: toml::Table = std::str::from_utf8(&k.files[file]).unwrap().parse().unwrap();
        for e in t[list].as_array().unwrap() {
            out.push(e["key"].as_str().unwrap().to_string());
        }
    }
    let t: toml::Table = std::str::from_utf8(&k.files["kit.toml"])
        .unwrap()
        .parse()
        .unwrap();
    out.extend(t["pictures"].as_table().unwrap().keys().cloned());
    out
}

const WORLD: &str = r##"
name = "THE KEYS"
start = [1, 1]
map = """
~~~~~
~..P~
~~~~~
"""

[legend]
"~" = "sea"
"." = "beach"
"P" = "port"

[[terrain]]
key = "sea"
name = "DEEP SEA"
picture = "terrain_deepsea"
pass = "impassable"

[[terrain]]
key = "beach"
name = "BEACH"
picture = "terrain_beach"
pass = "open"

[[terrain]]
key = "port"
name = "PORT"
picture = "terrain_porttown"
pass = "open"
door = true

[[door]]
at = [3, 1]
to = "port.quay"
square = [1, 1]
"##;

const PORT: &str = r##"
key = "port"
name = "PORT"
store = [{ thing = "cutlass", count = 2 }, { thing = "rum_flask", count = 3 }]

[[room]]
key = "quay"
name = "QUAY"
at = [0, 0]
wall = "room_palisade"
map = """
######
#.b.kD
#.s..#
######
"""

[room.legend]
"#" = "wall"
"." = "floor"
"b" = "barrels"
"k" = { creature = "deckhand" }
"s" = "store"
"D" = { thing = "wooden_door_palisade", to = "port.tavern" }

[[room]]
key = "tavern"
name = "TAVERN"
at = [5, 0]
wall = "room_panelling"
map = """
#####
D.t.#
#.K.#
#####
"""

[room.legend]
"#" = "wall"
"." = "floor"
"t" = "tavern_table"
"K" = { creature = "tavern_keeper" }
"D" = { thing = "wooden_door_panelling", to = "port.quay" }
"##;

fn adventure(credits: &str) -> String {
    format!(
        r#"
name = "THE KEYS"
kit = "../../kits/pirates"
credits = [{credits}]

[gold]
picture = "goldpile"

[area_door]
picture = "door_cavepass"

[floor]
picture = "room_roomfloor"
wall = "room_hull"
"#
    )
}

fn folder(credits: &str) -> Folder {
    Folder::default()
        .with("adventure.toml", &adventure(credits))
        .with("things.toml", "")
        .with("creatures.toml", "")
        .with("world.toml", WORLD)
        .with("regions/01-port.toml", PORT)
        .with_kit(kit())
}

fn built(f: &Folder) -> acs_bundle::Bundle {
    build(f).unwrap_or_else(|p| {
        panic!(
            "{}",
            p.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
        )
    })
}

#[test]
fn an_adventure_takes_only_what_it_uses() {
    let b = built(&folder(""));
    let a = &b.adventure;
    let names: Vec<&str> = a
        .things
        .iter()
        .filter(|t| !matches!(t.kind, ThingKind::Undefined))
        .map(|t| t.name.as_str())
        .collect();
    // The deckhand's and keeper's gear, the stock, the dressing, two doors,
    // the store and the built-ins; nothing else of the kit's 123.
    for n in [
        "CUTLASS",
        "RUM FLASK",
        "GUTTING KNIFE",
        "BARRELS",
        "TAVERN TABLE",
        "TRADER'S COUNTER",
        "WOODEN DOOR",
    ] {
        assert!(names.contains(&n), "{n} missing from {names:?}");
    }
    assert!(!names.contains(&"HALBERD"));
    assert_eq!(names.len(), 12, "{names:?}");
    // Kit order holds: the rum flask (a consumable) comes before the knife.
    assert_eq!(a.things[0].name, "RUM FLASK");
    assert_eq!(a.creatures.len(), 2);
    // Pictures: only those used, and the bundle's atlas holds just them.
    assert!(a.pictures.len() < 30, "{} pictures", a.pictures.len());
    let art = b.art.as_ref().unwrap();
    assert_eq!(art.places.len(), a.pictures.len() - 1);
    assert_eq!(art.tile, 64);
    assert!(acs_bundle::read(&acs_bundle::write(&b).unwrap()).is_ok());
}

#[test]
fn an_adventure_entry_replaces_the_kits() {
    let f = folder("").with(
        "things.toml",
        r#"
[[thing]]
key = "wooden_door_palisade"
name = "LOCKED DOOR"
type = "portal"
picture = "door_woodendoor_palisade"
two_way = true
access = { owners_of = "cutlass" }
"#,
    );
    let a = built(&f).adventure;
    let door = a
        .things
        .iter()
        .find(|t| t.name == "LOCKED DOOR")
        .expect("replaced");
    assert!(matches!(
        door.kind,
        ThingKind::Portal {
            access: Access::OwnersOf { .. },
            ..
        }
    ));
    // Only the tavern's wooden door is left of the kit's two.
    assert_eq!(a.things.iter().filter(|t| t.name == "WOODEN DOOR").count(), 1);
}

#[test]
fn the_kit_adventure_plays() {
    let a = built(&folder("")).adventure;
    let (mut g, _) = Game::new(
        a,
        3,
        Rules::default(),
        PlayerSetup {
            speed: 15,
            ..Default::default()
        },
    );
    g.place(0, Location::World { x: 2, y: 1 });
    g.apply(Command::Move { dir: Dir::E });
    assert!(matches!(
        g.players()[0].at,
        Location::Room {
            region: 1,
            room: 0,
            ..
        }
    ));
}

/// Every kit entry and picture taken at once: the whole kit builds, so
/// no entry names a picture or thing that isn't there.
#[test]
fn the_whole_pirate_kit_builds() {
    let k = kit();
    let keys = kit_keys(&k);
    let credits = keys
        .iter()
        .map(|k| format!("{k:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let f = folder(&credits).with(
        "adventure.toml",
        &adventure(&credits).replace("[gold]", "[limits]\nthings = 200\npictures = 256\n\n[gold]"),
    );
    let b = built(&f);
    let a = &b.adventure;
    let used = a
        .things
        .iter()
        .filter(|t| !matches!(t.kind, ThingKind::Undefined))
        .count();
    assert_eq!(used, 123 + 4, "the kit's things and the four built-ins");
    assert_eq!(a.creatures.len(), 53);
    assert_eq!(a.pictures.len(), 202 + 1);
}

const FANTASY_WORLD: &str = r##"
name = "THE MARCH"
start = [1, 1]
map = """
^^^^^
^""C^
^^^^^
"""

[legend]
"^" = "mountains"
'"' = "grassland"
"C" = "castle"

[[terrain]]
key = "mountains"
name = "MOUNTAINS"
picture = "terrain_mountains"
pass = "impassable"

[[terrain]]
key = "grassland"
name = "GRASSLAND"
picture = "terrain_grassland"
pass = "open"

[[terrain]]
key = "castle"
name = "CASTLE"
picture = "terrain_castle"
pass = "open"
door = true

[[door]]
at = [3, 1]
to = "castle.hall"
square = [1, 1]
"##;

const FANTASY_CASTLE: &str = r##"
key = "castle"
name = "CASTLE"
store = [{ thing = "longsword", count = 2 }, { thing = "healing_potion", count = 3 }]

[[room]]
key = "hall"
name = "GREAT HALL"
at = [0, 0]
wall = "room_castlestone"
map = """
######
#.t.kD
#.s..#
######
"""

[room.legend]
"#" = "wall"
"." = "floor"
"t" = "throne"
"k" = { creature = "knight" }
"s" = "store"
"D" = { thing = "wooden_door", to = "castle.crypt" }

[[room]]
key = "crypt"
name = "CRYPT"
at = [5, 0]
wall = "room_dungeonbrick"
map = """
#####
D.c.#
#.Z.#
#####
"""

[room.legend]
"#" = "wall"
"." = "floor"
"c" = "coffin"
"Z" = { creature = "skeleton" }
"D" = { thing = "iron_door", to = "castle.hall" }
"##;

fn fantasy(credits: &str, limits: &str) -> Folder {
    let kit = Folder::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kits/fantasy"))
        .expect("kits/fantasy");
    let adv = format!(
        r#"
name = "THE MARCH"
kit = "../../kits/fantasy"
credits = [{credits}]
{limits}
[gold]
picture = "goldcoins"

[area_door]
picture = "room_cavepass"

[floor]
picture = "room_roomfloor"
wall = "room_castlestone"
"#
    );
    Folder::default()
        .with("adventure.toml", &adv)
        .with("things.toml", "")
        .with("creatures.toml", "")
        .with("world.toml", FANTASY_WORLD)
        .with("regions/01-castle.toml", FANTASY_CASTLE)
        .with_kit(kit)
}

/// The fantasy kit (content.md 4.4) the same way: every entry and picture
/// at once builds, and a small adventure on it plays.
#[test]
fn the_whole_fantasy_kit_builds() {
    let f = fantasy("", "");
    let keys = kit_keys(f.kit.as_ref().unwrap());
    let credits = keys
        .iter()
        .map(|k| format!("{k:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let b = built(&fantasy(&credits, "[limits]\nthings = 200\npictures = 256\n"));
    let a = &b.adventure;
    let used = a
        .things
        .iter()
        .filter(|t| !matches!(t.kind, ThingKind::Undefined))
        .count();
    assert_eq!(used, 169 + 4, "the kit's things and the four built-ins");
    assert_eq!(a.creatures.len(), 46 + 6, "46 and the six recolour variants");
    assert_eq!(a.pictures.len(), 238 + 1);
    assert!(acs_bundle::read(&acs_bundle::write(&b).unwrap()).is_ok());
}

#[test]
fn a_fantasy_kit_adventure_plays() {
    let a = built(&fantasy("", "")).adventure;
    assert_eq!(a.creatures.len(), 2, "only the knight and the skeleton");
    let (mut g, _) = Game::new(
        a,
        3,
        Rules::default(),
        PlayerSetup {
            speed: 15,
            ..Default::default()
        },
    );
    g.place(0, Location::World { x: 2, y: 1 });
    g.apply(Command::Move { dir: Dir::E });
    assert!(matches!(
        g.players()[0].at,
        Location::Room {
            region: 1,
            room: 0,
            ..
        }
    ));
}

/// scene::layers (client.md 5): a thing is drawn over the space it
/// stands on, but what lies hidden between them stays hidden.
#[test]
fn a_thing_stands_on_its_ground_and_hides_what_is_under_it() {
    use acs_core::scene::{self, RoomScene};
    let f = folder("").with(
        "regions/01-port.toml",
        &PORT.replace(
            "\"b\" = \"barrels\"",
            "\"b\" = [\"barrels\", \"cutlass\", \"sand\"]",
        ),
    );
    let a = built(&f).adventure;
    let region = &a.regions[0];
    let quay = &region.rooms[0];
    let s = RoomScene::new(region, quay);
    let pic = |thing: &str| {
        let t = a.things.iter().find(|t| t.name == thing).unwrap();
        t.kind.picture().unwrap()
    };
    let layers = scene::layers(&a, region, quay, s.square(2, 1).unwrap());
    let floor = scene::floor_picture(&a).unwrap();
    assert_eq!(layers, vec![floor, pic("SAND"), pic("BARRELS")]);
    assert!(!layers.contains(&pic("CUTLASS")));
}

/// A fresh folder under the system's temporary folder for one test.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("acs-build-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

/// content.md 4.2: the kit path is relative and leads to a kit folder,
/// checked before the build reads anything of it.
#[test]
fn a_kit_path_must_be_relative_and_lead_to_a_kit() {
    let root = scratch("kitpath");
    let adv = root.join("adventures/a");
    std::fs::create_dir_all(&adv).unwrap();
    std::fs::create_dir_all(root.join("kits/k")).unwrap();
    std::fs::write(root.join("kits/k/kit.toml"), "name = \"k\"\n").unwrap();
    std::fs::create_dir_all(root.join("elsewhere")).unwrap();
    std::fs::write(root.join("elsewhere/private.txt"), "not for a bundle").unwrap();
    let with = |kit: &str| {
        // A TOML literal string: a Windows path's backslashes as they are.
        std::fs::write(adv.join("adventure.toml"), format!("kit = '{kit}'\n")).unwrap();
        Folder::read(&adv)
    };
    let ok = with("../../kits/k").expect("a kit beside the adventures");
    assert!(ok.kit.expect("the kit").files.contains_key("kit.toml"));
    for bad in [
        "../../elsewhere",
        "../..",
        "",
        "/",
        &root.join("kits/k").display().to_string(),
    ] {
        let e = with(bad).expect_err(bad);
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{bad}: {e}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// content.md 4.2: a file past the bundle reader's cap stops the build.
#[test]
fn an_oversized_source_file_stops_the_build() {
    let root = scratch("oversize");
    std::fs::write(root.join("adventure.toml"), "").unwrap();
    let f = std::fs::File::create(root.join("big.png")).unwrap();
    f.set_len(acs_bundle::ENTRY_MAX + 1).unwrap();
    drop(f);
    let e = Folder::read(&root).expect_err("over the cap");
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

/// content.md 3.1: keys are unique within a kind, so an own creature that
/// shares a kit thing's key replaces nothing, and the kit thing still
/// brings its picture.
#[test]
fn an_own_creature_does_not_shadow_a_kit_thing_of_its_key() {
    let f = folder("").with(
        "creatures.toml",
        "[[creature]]\nkey = \"rum_flask\"\nname = \"FLASK MAN\"\npicture = \"barrels\"\n",
    );
    let a = built(&f).adventure;
    assert!(a.things.iter().any(|t| t.name == "RUM FLASK"));
    assert!(a.creatures.iter().any(|c| c.name == "FLASK MAN"));
}

/// content.md 2, 4.1: the kit's credits follow the adventure's own in the
/// manifest, and kit.toml's text fields are text.
#[test]
fn the_kits_credits_reach_the_manifest() {
    let b = built(&folder("\"MY MAP\""));
    assert_eq!(b.manifest.credits[0], "MY MAP");
    assert!(
        b.manifest.credits[1].starts_with("Pirate kit art"),
        "{:?}",
        b.manifest.credits
    );
    let mut f = folder("");
    let kit = f.kit.as_mut().unwrap();
    let toml = String::from_utf8(kit.files["kit.toml"].clone())
        .unwrap()
        .replace("name = \"Pirates\"", "name = 3");
    kit.files.insert("kit.toml".into(), toml.into_bytes());
    let p: Vec<String> = build(&f).unwrap_err().iter().map(ToString::to_string).collect();
    assert!(
        p.iter().any(|m| m.contains("kit/kit.toml: name: should be text")),
        "{p:#?}"
    );
}

/// content.md 4.2: a folder of more files than the cap stops the build.
#[test]
fn a_source_folder_past_the_file_cap_stops_the_build() {
    let root = scratch("manyfiles");
    for i in 0..=acs_build::FOLDER_FILES_MAX {
        std::fs::write(root.join(format!("f{i}.txt")), "").unwrap();
    }
    let e = Folder::read(&root).expect_err("over the cap");
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "{e}");
    let _ = std::fs::remove_dir_all(&root);
}
