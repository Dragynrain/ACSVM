// SPDX-License-Identifier: GPL-3.0-or-later

//! `acs remake` (docs/sharing.md 5.1) on the private corpus: each disk in
//! `amiga/roepipi` with a map beside it (`DISK.map.toml`, never in the
//! repository) is remade on the fantasy kit. A map's gaps (stock pictures
//! the kit has nothing for yet) are printed, not failed; any other problem
//! fails. Without `ACSVM_CORPUS` this passes with a "skipped" note.

use acs_build::remake::remake;
use acs_build::Folder;
use acs_core::{decode, Image};
use std::path::{Path, PathBuf};

const GAP: &str = "no kit picture for it yet";

#[test]
fn coco_maps_remake_on_the_fantasy_kit() {
    let Some(corpus) = std::env::var_os("ACSVM_CORPUS").map(PathBuf::from) else {
        eprintln!("skipped: ACSVM_CORPUS not set");
        return;
    };
    let dir = corpus.join("amiga").join("roepipi");
    let kit_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kits/fantasy");
    let kit = Folder::read(&kit_dir).expect("kits/fantasy");
    let mut maps = 0;
    for disk in ["Coco_Eng", "Coco95_Eng"] {
        let map_path = dir.join(format!("{disk}.map.toml"));
        let Ok(map) = std::fs::read_to_string(&map_path) else {
            eprintln!("{disk}: no map beside it, skipped");
            continue;
        };
        maps += 1;
        let image =
            Image::open(&dir.join(format!("{disk}.adf")), None).unwrap_or_else(|e| panic!("{disk}: {e}"));
        let adv = decode(&image).unwrap_or_else(|e| panic!("{disk}: {e}")).adventure;
        match remake(&adv, &map, &kit) {
            Ok((_, report)) => eprintln!("{disk}: remakes, {report:?}"),
            Err(problems) => {
                let (gaps, other): (Vec<_>, Vec<_>) = problems.iter().partition(|p| p.message.contains(GAP));
                eprintln!("{disk}: {} stock pictures with no kit picture yet", gaps.len());
                for g in &gaps {
                    eprintln!("  {g}");
                }
                assert!(other.is_empty(), "{disk}: {other:#?}");
            }
        }
    }
    if maps == 0 {
        eprintln!("skipped: no maps in {}", dir.display());
    }
}
