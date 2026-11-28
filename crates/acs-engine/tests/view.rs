// SPDX-License-Identifier: GPL-3.0-or-later

//! The client's queries (`src/view.rs`, client.md 1) against the commands
//! they stand for, on a synthetic adventure built byte by byte with
//! acs-core's fixture builder. No real adventure data.

#[path = "../../acs-core/tests/common/mod.rs"]
mod common;

use acs_core::layout::world_map as wm;
use acs_core::{decode, Adventure, Platform};
use acs_engine::inventory::GOLD;
use acs_engine::{Command, DropRefusal, Event, Game, Location, PlayerSetup, ReadyRefusal, Rules};
use common::{Fixture, RegionSpec, RoomSpec};

const SWORD: u16 = 1; // melee weapon, usable by anyone
const BOW: u16 = 2; // missile weapon, usable by anyone
const CLAWS: u16 = 3; // melee weapon, usable only by its owner
const SHIELD: u16 = 4; // armor, usable by anyone
const ROCK: u16 = 5; // treasure
const CHARM: u16 = 9; // magic spell
const CROWN: u16 = 40; // treasure, never given

/// One region with one empty room, HALL (10 x 6, walls included).
fn adventure(platform: Platform) -> Adventure {
    let mut f = Fixture::new(platform);
    f.header("VIEW", "", "");
    f.thing(SWORD as usize, "SWORD", [0x04, 5, 10, 0]);
    f.extended(None, 0, [5, 0, 20 | 0x40]);
    f.thing(BOW as usize, "BOW", [0x03, 3, 10, 1]);
    f.extended(None, 1, [3, 0, 21 | 0x40]);
    f.thing(CLAWS as usize, "CLAWS", [0x04, 0, 0, 2]);
    f.extended(None, 2, [4, 0, 22]);
    f.thing(SHIELD as usize, "SHIELD", [0x05, 10, 10, 3]);
    f.extended(None, 3, [0, 0, 23 | 0x40]);
    f.thing(ROCK as usize, "ROCK", [0x01, 2, 1, 4]);
    f.thing(CHARM as usize, "CHARM", [0x06, 5, 0, 0]);
    f.thing(CROWN as usize, "CROWN", [0x01, 2, 100, 8]);
    f.thing(GOLD as usize, "GOLD", [0x01, 1, 1, 9]);
    f.thing(127, "EMPTY FLOOR", [0x00, 1, 0, 0]);
    f.thing(128, "ROOM BORDER", [0x00, 12, 0, 0]);
    f.region(RegionSpec {
        name: "VAULT",
        rooms: vec![RoomSpec {
            name: "HALL",
            w: 10,
            h: 6,
            wall: 12,
            ..Default::default()
        }],
        portals: vec![[0, 0]],
        ..Default::default()
    });
    let w = f.l.world_map;
    f.put(w + wm::TERRAIN, &[1 | 1 << 6, 0]);
    f.put(w + wm::START_X, &[20, 20]);
    decode(&f.build()).expect("decodes").adventure
}

fn game(platform: Platform) -> Game {
    let mut g = Game::new(
        adventure(platform),
        1,
        Rules { diagonals: true },
        PlayerSetup {
            speed: 15,
            ..Default::default()
        },
    )
    .0;
    for t in [SWORD, BOW, CLAWS, SHIELD, ROCK, CHARM] {
        g.give(0, t);
    }
    g.place(
        0,
        Location::Room {
            region: 1,
            room: 0,
            x: 5,
            y: 3,
        },
    );
    g
}

fn both(test: impl Fn(Platform)) {
    test(Platform::Pc);
    test(Platform::C64);
}

const THINGS: [u16; 8] = [SWORD, BOW, CLAWS, SHIELD, ROCK, CHARM, CROWN, GOLD];

#[test]
fn ready_refusal_is_what_ready_says() {
    both(|p| {
        let g = game(p);
        for t in THINGS {
            let ev = g.clone().apply(Command::Ready { thing: t });
            let said = ev.iter().find_map(|e| match e {
                Event::ReadyRefused { reason, .. } => Some(*reason),
                _ => None,
            });
            assert_eq!(g.ready_refusal(0, t), said, "thing {t}: {ev:?}");
        }
        assert_eq!(g.ready_refusal(0, ROCK), Some(ReadyRefusal::NotWeaponOrArmor));
        assert_eq!(g.ready_refusal(0, CROWN), Some(ReadyRefusal::NotCarried));
        assert_eq!(g.ready_refusal(0, SWORD), None);
        assert_eq!(g.ready_refusal(3, SWORD), Some(ReadyRefusal::NotCarried));
    });
}

#[test]
fn drop_refusal_is_what_a_drop_here_says() {
    both(|p| {
        let mut g = game(p);
        for t in THINGS {
            let ev = g.clone().apply(Command::Drop { thing: t, dir: None });
            let said = ev.iter().find_map(|e| match e {
                Event::DropRefused { reason, .. } => Some(*reason),
                _ => None,
            });
            assert_eq!(g.drop_refusal(0, t), said, "thing {t}: {ev:?}");
        }
        assert_eq!(g.drop_refusal(0, CHARM), Some(DropRefusal::MagicSpell));
        assert_eq!(g.drop_refusal(0, CLAWS), Some(DropRefusal::OwnerOnly));
        assert_eq!(g.drop_refusal(0, GOLD), Some(DropRefusal::NotCarried));
        g.give(0, GOLD);
        assert_eq!(g.drop_refusal(0, GOLD), None);
    });
}

#[test]
fn the_rounds_first_add_is_the_one_pending() {
    both(|p| {
        let mut g = game(p);
        assert!(g.pending_add().is_none());
        assert!(g.room_for_newcomer());
        for name in ["ANNA", "BERT"] {
            let ev = g.apply(Command::CreatePlayer {
                name: name.into(),
                picture: None,
            });
            assert!(ev.contains(&Event::AddRequested), "{ev:?}");
        }
        // Characters 6.4: the second changes nothing.
        assert_eq!(g.pending_add().map(|n| n.name()), Some("ANNA"));
        let mut added = None;
        for _ in 0..50 {
            for e in g.apply(Command::Wait) {
                if let Event::PlayerAdded { player, .. } = e {
                    added = Some(player);
                }
            }
            if added.is_some() {
                break;
            }
        }
        let added = added.expect("joins at the round's end");
        assert_eq!(g.players()[added].name, "ANNA");
        assert!(g.pending_add().is_none());
        assert_eq!(g.players().len(), 2);
    });
}
