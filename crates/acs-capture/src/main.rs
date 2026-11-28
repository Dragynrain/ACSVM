// SPDX-License-Identifier: GPL-3.0-or-later

//! `acs-capture`: the behavior capture harness's command line.

use acs_capture::script::Session;
use acs_capture::timing::Stats;
use acs_capture::vice::{Options, Vice};
use acs_capture::{experiment, paths, scenario};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Distils `OUT/runs.jsonl` into `OUT/summary.json` and prints it.
fn write_summary(out: &Path, speed: u8) {
    let summary = experiment::summarize(&out.join("runs.jsonl"), speed).expect("summary");
    let text = serde_json::to_string_pretty(&summary).unwrap_or_default();
    std::fs::write(out.join("summary.json"), &text).expect("summary.json");
    println!("{text}");
}

/// Per-run timing (docs/capture.md 2.7): one line per run in `timing.jsonl`
/// next to `runs.jsonl`, and a short line on stderr.
struct RunTimer {
    file: std::fs::File,
    started: Instant,
    at_start: Stats,
    run_started: Instant,
    before: Stats,
}

impl RunTimer {
    fn new(out: &Path, stats: &Stats) -> Result<RunTimer, String> {
        Ok(RunTimer {
            file: std::fs::File::create(out.join("timing.jsonl"))
                .map_err(|e| format!("timing.jsonl: {e}"))?,
            started: Instant::now(),
            at_start: stats.clone(),
            run_started: Instant::now(),
            before: stats.clone(),
        })
    }

    fn start(&mut self, stats: &Stats) {
        self.run_started = Instant::now();
        self.before = stats.clone();
    }

    fn done(&mut self, run: usize, stats: &Stats) {
        let wall = self.run_started.elapsed();
        let d = stats.since(&self.before);
        let mut j = d.to_json(wall);
        j["run"] = run.into();
        let _ = writeln!(self.file, "{j}");
        eprintln!(
            "run {run} done ({:.0}s): {}",
            self.started.elapsed().as_secs_f64(),
            d.line(wall)
        );
    }

    fn total(&mut self, stats: &Stats) {
        let wall = self.started.elapsed();
        let d = stats.since(&self.at_start);
        let mut j = d.to_json(wall);
        j["run"] = "total".into();
        let _ = writeln!(self.file, "{j}");
        eprintln!("all runs: {}", d.line(wall));
    }
}

#[derive(Parser)]
#[command(about = "Drive VICE over its binary monitor to measure the original program")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

// Parsed once at start-up, so the size of the scenario variant does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
enum Cmd {
    /// Write a scenario adventure disk (docs/capture.md section 7).
    Scenario {
        /// Scenario name: move-basic, or loose (docs/capture.md 10.8).
        name: String,
        /// Output .d64 (outside the repository).
        out: PathBuf,
        /// Blank adventure disk made by the original program, to write over
        /// (default: ACSVM_CAPTURE_TEMPLATE).
        #[arg(long)]
        template: Option<PathBuf>,
        /// Also write a retired player of ours with these stats (`key=value`
        /// pairs over move-basic's rolled player: con, lf, str, dex, spd,
        /// wis, pow, size, dodge, parry, armor, melee, missile, name; own,
        /// hold and wear take our kit (blade, bow, mail; own joins them
        /// with +), md 0..3, gold 0..25000, goods the values to sell).
        #[arg(long)]
        player: Option<String>,
        /// Also put an obstacle on room square 5,4 (east of the entry).
        #[arg(long)]
        obstacle: bool,
        /// Treasures of these weights (comma-separated) in a row east of
        /// the room's entry square.
        #[arg(long, value_delimiter = ',')]
        weights: Vec<u16>,
        /// Also give the player a spell of ours: COST (shows a long
        /// message) or COST:ACTION:PARAM (numbers, 0x.. for hex). Repeat
        /// for more spells (things 80, 79, ..).
        #[arg(long)]
        spell: Vec<String>,
        /// Also give the player a magic item of ours that acts when used:
        /// ACTION:PARAM (10:2 shows a long message).
        #[arg(long)]
        item: Option<String>,
        /// Also write a second retired player (same `key=value` pairs over
        /// move-basic's player; set name=U).
        #[arg(long)]
        player2: Option<String>,
        /// loose: the player owns the locked door's key.
        #[arg(long)]
        key: bool,
        /// loose: passing the locked door destroys the key.
        #[arg(long)]
        lock_destroy: bool,
        /// loose: the player owns no magic item (it carries nothing).
        #[arg(long)]
        no_item: bool,
        /// loose: weights of the things to take (comma-separated; N, or
        /// x20:N to store it with the x20 bit), the rest weigh 1.
        #[arg(long, value_delimiter = ',')]
        take_weights: Vec<String>,
        /// A creature of ours in the room (repeatable; resident slots 0,
        /// 1, ..): key=value pairs, x, y, align, aggressive, brave and the
        /// --player stats (docs/capture.md 10.10).
        #[arg(long)]
        creature: Vec<String>,
        /// A second room (SIDE ROOM) and a one-way portal to its square
        /// 2,4 on room square 7,4 (docs/capture.md 10.10.3).
        #[arg(long)]
        side_room: bool,
        /// The side portal: one-way (default), two-way (the two-way bit
        /// set) or region (one-way into a second region's room, FAR ROOM;
        /// docs/capture.md 10.29).
        #[arg(long, default_value = "one-way")]
        side_door: String,
        /// The region's random creature 0 (the --creature keys) and room
        /// 0's chance for it, 0..15 (5% each) (docs/capture.md 10.14).
        #[arg(long)]
        random_creature: Option<String>,
        #[arg(long, default_value_t = 0)]
        room_chance: u8,
        /// The side room's chance for random creature 0, 0..15.
        #[arg(long, default_value_t = 0)]
        side_chance: u8,
        /// move-basic: a treasure of ours on room 0 square X,Y (weight W,
        /// default 1): `X,Y[,W]`. Repeatable (things 60, 61, ..).
        #[arg(long)]
        thing: Vec<String>,
        /// A pile of gold (thing 81) on room 0 square X,Y: `X,Y,AMOUNT`.
        /// Repeatable.
        #[arg(long)]
        gold: Vec<String>,
        /// Our melee weapon's stats (thing 59): `key=value` pairs power,
        /// adj (-35..40, multiples of 5), break (0..15), magic, once, anyone
        /// (0 or 1; anyone=0: owner only, 10.43). Who has it: the kit keys of --player and --creature (own=,
        /// hold=, wear=, md=; docs/capture.md 10.15).
        #[arg(long)]
        blade: Option<String>,
        /// Our missile weapon's stats (thing 41): as --blade, power 0..15,
        /// and range (2..9).
        #[arg(long)]
        bow: Option<String>,
        /// Our armor's stats (thing 40): as --blade, adj -65..10.
        #[arg(long)]
        mail: Option<String>,
        /// move-basic: the region's store (thing 83) on room 0 square X,Y
        /// (docs/capture.md 10.17).
        #[arg(long)]
        store: Option<String>,
        /// The store's stock: treasures of ours (things 1, 2, ..) of these
        /// values, `V` or `VxCOUNT` (1..3) joined by `+`. The player's own
        /// treasures to sell are `--player goods=...` (things 13, ..).
        #[arg(long)]
        stock: Option<String>,
        /// A random creature of the world map (repeatable; slots 0, 1, ..):
        /// the --creature keys plus terrain (0..15, default 0 the field) and
        /// chance (the code 0..15, default 15 = 60 %; docs/capture.md 10.19).
        #[arg(long)]
        map_creature: Vec<String>,
        /// A patch of GRASS (terrain 5) on the map: `X0,Y0,X1,Y1`, inclusive.
        #[arg(long)]
        patch: Option<String>,
        /// Encounter area n's item list in place of the template's
        /// (repeatable): `N:X,Y,THING,PARAM/X,Y,THING,PARAM..` (empty after
        /// the colon for none); things 42..49 become treasures of ours, 83
        /// the store (docs/capture.md 10.26).
        #[arg(long)]
        area_list: Vec<String>,
        /// Our magic item disappears after use (docs/capture.md 10.31).
        #[arg(long)]
        item_once: bool,
        /// When our magic item acts: `use`, `pickup`, `drop`, joined by
        /// `+` (default use; docs/capture.md 10.42).
        #[arg(long)]
        item_when: Option<String>,
        /// A fixed thing of ours on a room 0 square (repeatable):
        /// `KIND:X,Y`, KIND space, custom-space or custom-obstacle
        /// (docs/capture.md 10.32).
        #[arg(long)]
        room_thing: Vec<String>,
        /// Bytes written into the world map block (repeatable): `OFF:HEX..`,
        /// the offset from the block's start and the bytes, both hex, e.g.
        /// `806:0042` (docs/capture.md 10.34).
        #[arg(long)]
        map_bytes: Vec<String>,
        /// A thing's "ACS may add" count (repeatable): `THING:N`, N 0..15,
        /// the thing block's + 0x800 high nibble (docs/capture.md 10.38).
        #[arg(long)]
        may_add: Vec<String>,
        /// A thing of ours byte for byte (repeatable; docs/capture.md
        /// 10.40): `SLOT[=HEX8][@SQ/SQ..]`, the four property bytes in hex,
        /// squares `[s]X,Y[,P]` (s: the side room), on top of the rest.
        #[arg(long)]
        put: Vec<String>,
        /// A master creature of ours (repeatable): `N:SPEC`, the --creature
        /// keys (docs/capture.md 10.40).
        #[arg(long)]
        master: Vec<String>,
        /// A long message of ours (repeatable): `N:TEXT`, message N
        /// (1..), the text stored as is, 256 characters padded with
        /// spaces (docs/capture.md 10.45).
        #[arg(long)]
        long_message: Vec<String>,
    },
    /// Run an experiment from a scenario snapshot (docs/capture.md 4).
    Run {
        /// Experiment: move-basic (world map) or move-room (the same pushes
        /// in the room behind the map door; the snapshot is taken there);
        /// refuse (docs/capture.md 10.2: from the first turn of a disk made
        /// with --obstacle and a fast player); acts (a table of cases,
        /// 10.8), weight, cast, profile-check, item, drift, turns (10.10)
        /// or mem (watched bytes and rolls, 10.12).
        name: String,
        /// Snapshot taken at the scenario's first player turn.
        #[arg(long)]
        snapshot: PathBuf,
        /// The scenario disk (attached to drive 8).
        #[arg(long)]
        disk: PathBuf,
        /// Output folder (outside the repository): runs.jsonl, summary.json.
        #[arg(long)]
        out: PathBuf,
        /// Repetitions, each with a different idle start (jitter).
        #[arg(long, default_value_t = 5)]
        runs: usize,
        /// Index of the first run (sets its jitter), to split a batch over
        /// several VICE sessions.
        #[arg(long, default_value_t = 0)]
        first: usize,
        /// Split the runs over this many VICE processes side by side, in
        /// OUT/part0.. on copies of the disk, and join their output.
        #[arg(long, default_value_t = 1)]
        jobs: usize,
        /// cast: open the menu and choose the spell once, save OUT/menu.vsf
        /// there, and start every run from it (jitter idled in the menu);
        /// each run ends at the outcome screen (docs/capture.md 10.7).
        #[arg(long)]
        from_menu: bool,
        /// cast --from-menu: set the random state byte to the run's index
        /// (0..255) just before the tap (docs/capture.md 10.9).
        #[arg(long)]
        set_random_state: bool,
        /// Jitter of run n: n x step mod range idle instructions before the
        /// run's input (docs/capture.md 4.3, 10.5).
        #[arg(long, default_value_t = 7_919)]
        jitter_step: u64,
        #[arg(long, default_value_t = 1_000_000)]
        jitter_range: u64,
        /// weight: how many things the row holds.
        #[arg(long, default_value_t = 9)]
        weight_items: usize,
        /// The player's Speed, for our engine's prediction in the summary.
        #[arg(long, default_value_t = 6)]
        speed: u8,
        /// drift: what to cast first (none, spell1, spell1-spell2).
        #[arg(long, default_value = "none")]
        plan: String,
        /// turns: the players' names, first player first (comma-separated).
        #[arg(long, default_value = "T")]
        players: String,
        /// mem: bytes to watch, hex, comma-separated (researcher addresses,
        /// docs/capture.md section 9).
        #[arg(long)]
        watch: Option<String>,
        /// mem: bytes to set first, ADDR=VALUE (hex address, decimal value).
        /// Repeatable.
        #[arg(long)]
        set: Vec<String>,
        /// mem: instructions to run (default 40 million).
        #[arg(long, default_value_t = 40_000_000)]
        run_for: u64,
        /// mem: answer messages on creatures' turns with the button; the
        /// players' names, comma-separated (docs/capture.md 10.14.4).
        #[arg(long)]
        answer: Option<String>,
        /// mem, with --answer: answer the death message (the one offering
        /// F1) with F1, "continue playing from here" (docs/capture.md 10.22).
        #[arg(long)]
        death_f1: bool,
        /// mem: read the watched bytes from RAM, under the ROMs (10.22).
        #[arg(long)]
        ram: bool,
        /// mem, with --answer: also press the button, whoever moves, for
        /// any message holding one of these words, comma-separated
        /// (docs/capture.md 10.22).
        #[arg(long)]
        answer_text: Option<String>,
        /// mem: save a snapshot with disks at each run's end,
        /// OUT/end{run}.vsf, to go on from there with a script (10.28).
        #[arg(long)]
        end_dump: bool,
        /// mem: the stick from the run's start, DIR:N,DIR:N,.. (each held
        /// N instructions, k and m suffixes; `none` lets go), then let go.
        #[arg(long)]
        push: Option<String>,
        /// mem: stop when the movement bar refills (the next turn).
        #[arg(long)]
        until_refill: bool,
        /// mem: log every draw of the random state (a checkpoint on stores
        /// to it): the raw number and the raster line.
        #[arg(long)]
        draws: bool,
        /// turns: bytes to read at each turn's start, hex, comma-separated.
        #[arg(long)]
        peek: Option<String>,
        /// turns: the players that walk into the room (default: all).
        #[arg(long)]
        enter: Option<String>,
        /// turns: a player's route after the map door, on the same turn:
        /// NAME=MOVES, moves like e3 (3 squares east) separated by commas;
        /// a move ends early when the place changes. NAME@K=MOVES walks
        /// them at the start of the player's K-th turn instead. Repeatable.
        #[arg(long)]
        route: Vec<String>,
        /// drift: walk each turn out (east, then west) instead of idling it.
        #[arg(long)]
        walk: bool,
        /// acts: the table of cases (refuse, use, take, obstacle, exit,
        /// lock; docs/capture.md 10.8). `run refuse` is `run acts --table
        /// refuse`.
        #[arg(long, default_value = "refuse")]
        table: String,
        /// drift: turns to read after the casts.
        #[arg(long, default_value_t = 40)]
        turns: usize,
        /// The glyph table for reading the profile (default:
        /// ACSVM_CAPTURE_GLYPHS).
        #[arg(long)]
        glyphs: Option<PathBuf>,
        /// Reset drive 8 after every snapshot restore: cures a snapshot
        /// whose drive never serves its timer interrupt (docs/capture.md
        /// 10.21). Every run first checks the drive once and warns.
        #[arg(long)]
        reset_drive: bool,
    },
    /// Distil a runs.jsonl into summary.json.
    Summarize {
        runs: PathBuf,
        /// The player's Speed, for our engine's prediction.
        #[arg(long, default_value_t = 6)]
        speed: u8,
    },
    /// Learn or read screen text (docs/capture.md 5.3).
    Glyphs {
        /// learn (add new cells of the shots to the table, unlabelled) or
        /// read (print the shots as text; with --profile, the stats too).
        action: String,
        /// Screenshots of the inner screen (any integer scale).
        shots: Vec<PathBuf>,
        /// The glyph table (default: ACSVM_CAPTURE_GLYPHS); learn creates it.
        #[arg(long)]
        glyphs: Option<PathBuf>,
        /// read: also parse the profile screen's stats.
        #[arg(long)]
        profile: bool,
    },
    /// Save a snapshot just before a roll (docs/capture.md 10.11): from a
    /// scenario's first-turn snapshot, play up to MOMENT (item-menu,
    /// turn-end, turn-end-walked, next-turn) and save OUT there, with disks.
    Snap {
        moment: String,
        #[arg(long)]
        snapshot: PathBuf,
        #[arg(long)]
        disk: PathBuf,
        /// The snapshot to write (outside the repository); a screenshot of
        /// the same name goes beside it.
        #[arg(long)]
        out: PathBuf,
        /// turn-end-walked: squares to walk east first.
        #[arg(long, default_value_t = 1)]
        walk: i32,
        /// turn-end: stop once the movement bar is this many pixels or fewer.
        #[arg(long, default_value_t = 1)]
        bar_left: usize,
        /// Cast first, as drift does (none, spell1, spell1-spell2).
        #[arg(long, default_value = "none")]
        plan: String,
        /// Reset drive 8 after every snapshot restore: cures a snapshot
        /// whose drive never serves its timer interrupt (docs/capture.md
        /// 10.21). Every run first checks the drive once and warns.
        #[arg(long)]
        reset_drive: bool,
    },
    /// Run a line script (see `script.rs`) against a fresh VICE.
    Script {
        /// The script file, or `-` for stdin.
        script: PathBuf,
        /// Folder for screenshots and snapshots (outside the repository).
        #[arg(long)]
        out: PathBuf,
        /// Autostart this disk image.
        #[arg(long)]
        boot: Option<PathBuf>,
        /// Attach this disk image to drive 8 without booting it.
        #[arg(long)]
        disk: Option<PathBuf>,
        /// Restore this snapshot first.
        #[arg(long)]
        snapshot: Option<PathBuf>,
        /// Show VICE's window.
        #[arg(long)]
        visible: bool,
        /// NAME=VALUE: replaces `${NAME}` in the script.
        #[arg(long = "var")]
        vars: Vec<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Scenario {
            name,
            out,
            template,
            player,
            obstacle,
            weights,
            spell,
            item,
            player2,
            key,
            lock_destroy,
            no_item,
            take_weights,
            creature,
            side_room,
            side_door,
            random_creature,
            room_chance,
            side_chance,
            thing,
            gold,
            blade,
            bow,
            mail,
            store,
            stock,
            map_creature,
            patch,
            area_list,
            item_once,
            item_when,
            room_thing,
            map_bytes,
            may_add,
            put,
            master,
            long_message,
        } => {
            let puts: Vec<scenario::Put> = put
                .iter()
                .map(|t| scenario::Put::parse(t).unwrap_or_else(|e| fail(&e)))
                .collect();
            let masters: Vec<(u8, scenario::Resident)> = master
                .iter()
                .map(|t| scenario::master(t).unwrap_or_else(|e| fail(&e)))
                .collect();
            let kit = |k: scenario::Kit, t: Option<String>| {
                t.map(|t| scenario::KitSpec::parse(k, &t).unwrap_or_else(|e| fail(&e)))
            };
            let (blade, bow, mail) = (
                kit(scenario::Kit::Blade, blade),
                kit(scenario::Kit::Bow, bow),
                kit(scenario::Kit::Mail, mail),
            );
            let nums = |t: &str, n: std::ops::RangeInclusive<usize>| -> Vec<u16> {
                let v: Vec<u16> = t
                    .split(',')
                    .map(|x| {
                        x.trim()
                            .parse()
                            .unwrap_or_else(|_| fail(&format!("{t}: numbers")))
                    })
                    .collect();
                if !n.contains(&v.len()) {
                    fail(&format!("{t}: want {n:?} numbers"));
                }
                v
            };
            let things: Vec<Vec<u16>> = thing.iter().map(|t| nums(t, 2..=3)).collect();
            let store = store.map(|t| {
                let v = nums(&t, 2..=2);
                (v[0] as u8, v[1] as u8)
            });
            let stock = scenario::Ware::list(stock.as_deref().unwrap_or("")).unwrap_or_else(|e| fail(&e));
            let gold: Vec<(u8, u8, u16)> = gold
                .iter()
                .map(|t| {
                    let v = nums(t, 3..=3);
                    (v[0] as u8, v[1] as u8, v[2])
                })
                .collect();
            let map_creatures: Vec<scenario::MapCreature> = map_creature
                .iter()
                .map(|c| scenario::MapCreature::parse(c).unwrap_or_else(|e| fail(&e)))
                .collect();
            let patch = patch.map(|t| {
                let v = nums(&t, 4..=4);
                (v[0] as u8, v[1] as u8, v[2] as u8, v[3] as u8)
            });
            let room_things: Vec<scenario::RoomThing> = room_thing
                .iter()
                .map(|t| scenario::room_thing(t).unwrap_or_else(|e| fail(&e)))
                .collect();
            let area_lists: Vec<scenario::AreaList> = area_list
                .iter()
                .map(|t| {
                    let (n, rest) = t
                        .split_once(':')
                        .unwrap_or_else(|| fail(&format!("{t}: N:items")));
                    let n: u8 = n
                        .trim()
                        .parse()
                        .unwrap_or_else(|_| fail(&format!("{t}: bad area")));
                    let items = rest
                        .split('/')
                        .filter(|i| !i.trim().is_empty())
                        .map(|i| {
                            let v = nums(i, 4..=4);
                            (v[0] as u8, v[1] as u8, v[2] as u8, v[3] as u8)
                        })
                        .collect();
                    (n, items)
                })
                .collect();
            let random_creature =
                random_creature.map(|c| scenario::Resident::parse(&c).unwrap_or_else(|e| fail(&e)));
            let side = side_room.then_some(((7, 4), (2, 4)));
            let side_door = scenario::SideDoor::parse(&side_door).unwrap_or_else(|e| fail(&e));
            let residents: Vec<scenario::Resident> = creature
                .iter()
                .map(|c| scenario::Resident::parse(c).unwrap_or_else(|e| fail(&e)))
                .collect();
            let player2 = player2.map(|p| scenario::Player::default().with(&p).unwrap_or_else(|e| fail(&e)));
            let spells: Vec<scenario::Spell> = spell
                .iter()
                .map(|t| scenario::Spell::parse(t).unwrap_or_else(|e| fail(&e)))
                .collect();
            let item = item.map(|t| {
                let s = scenario::Spell::parse(&format!("0:{t}")).unwrap_or_else(|e| fail(&e));
                (s.action, s.param)
            });
            paths::outside_repo(&out).unwrap_or_else(|e| fail(&e));
            let template = template.or_else(|| std::env::var_os("ACSVM_CAPTURE_TEMPLATE").map(PathBuf::from));
            if template.as_deref().is_some_and(|t| paths::same_file(t, &out)) {
                fail(&format!(
                    "{}: the output would overwrite the template",
                    out.display()
                ));
            }
            let template = template
                .map(|p| std::fs::read(&p).unwrap_or_else(|e| fail(&format!("{}: {e}", p.display()))));
            if template.is_none() {
                eprintln!("note: no template; the original program will refuse this disk");
            }
            let mut img = match name.as_str() {
                "move-basic" => {
                    let player =
                        player.map(|p| scenario::Player::default().with(&p).unwrap_or_else(|e| fail(&e)));
                    let s = scenario::MoveBasic {
                        player,
                        obstacle: obstacle.then_some((5, 4)),
                        weights: weights.clone(),
                        spells: spells.clone(),
                        item,
                        player2,
                        residents: residents.clone(),
                        side,
                        side_door,
                        random_creature: random_creature.clone(),
                        room_chance,
                        side_chance,
                        takes: things.iter().map(|v| (v[0] as u8, v[1] as u8)).collect(),
                        take_weights: things
                            .iter()
                            .map(|v| {
                                scenario::weight_bytes(v.get(2).copied().unwrap_or(1))
                                    .unwrap_or_else(|e| fail(&e))
                            })
                            .collect(),
                        quiet_takes: true,
                        gold: gold.clone(),
                        blade,
                        bow,
                        mail,
                        store,
                        stock: stock.clone(),
                        map_creatures: map_creatures.clone(),
                        patch,
                        area_lists: area_lists.clone(),
                        room_things: room_things.clone(),
                        puts: puts.clone(),
                        masters: masters.clone(),
                        ..scenario::MoveBasic::default()
                    };
                    s.check().unwrap_or_else(|e| fail(&e));
                    scenario::move_basic(&s, template.as_deref())
                }
                // docs/capture.md 10.8: --player goes over its Speed 6,
                // Wisdom 20 player; its item, things and doors are fixed.
                "loose" => {
                    let mut s =
                        scenario::MoveBasic::loose(player.as_deref().unwrap_or(""), key, lock_destroy)
                            .unwrap_or_else(|e| fail(&e));
                    s.player2 = player2;
                    s.spells = spells.clone();
                    s.residents = residents.clone();
                    s.side = side;
                    s.side_door = side_door;
                    (s.store, s.stock) = (store, stock.clone());
                    (s.blade, s.bow, s.mail) = (blade, bow, mail);
                    if no_item {
                        s.item = None;
                    }
                    (s.puts, s.masters) = (puts.clone(), masters.clone());
                    s.take_weights = take_weights
                        .iter()
                        .map(|w| scenario::take_weight(w).unwrap_or_else(|e| fail(&e)))
                        .collect();
                    s.check().unwrap_or_else(|e| fail(&e));
                    scenario::move_basic(&s, template.as_deref())
                }
                other => fail(&format!("unknown scenario {other}")),
            };
            if item_once {
                scenario::item_once(&mut img);
            }
            if let Some(w) = &item_when {
                scenario::item_when(&mut img, w).unwrap_or_else(|e| fail(&e));
            }
            for m in &map_bytes {
                scenario::map_bytes(&mut img, m).unwrap_or_else(|e| fail(&e));
            }
            for m in &may_add {
                scenario::may_add(&mut img, m).unwrap_or_else(|e| fail(&e));
            }
            for m in &long_message {
                scenario::long_message(&mut img, m).unwrap_or_else(|e| fail(&e));
            }
            std::fs::write(&out, &img.data).unwrap_or_else(|e| fail(&e.to_string()));
            println!("wrote {} ({} bytes)", out.display(), img.data.len());
        }
        Cmd::Run {
            name,
            snapshot,
            disk,
            out,
            runs,
            first,
            jobs,
            from_menu,
            set_random_state,
            weight_items,
            jitter_step,
            jitter_range,
            speed,
            plan,
            turns,
            glyphs,
            table,
            walk,
            players,
            enter,
            route,
            watch,
            set,
            run_for,
            until_refill,
            answer,
            death_f1,
            ram,
            answer_text,
            end_dump,
            push,
            draws,
            peek,
            reset_drive,
        } => {
            let push =
                acs_capture::memwatch::parse_push(push.as_deref().unwrap_or("")).unwrap_or_else(|e| fail(&e));
            let watch = acs_capture::memwatch::parse_addrs(watch.as_deref().unwrap_or(""))
                .unwrap_or_else(|e| fail(&e));
            let peek = acs_capture::memwatch::parse_addrs(peek.as_deref().unwrap_or(""))
                .unwrap_or_else(|e| fail(&e));
            let sets: Vec<(u16, u8)> = set
                .iter()
                .map(|s| acs_capture::memwatch::parse_set(s).unwrap_or_else(|e| fail(&e)))
                .collect();
            let routes: Vec<(String, acs_capture::turns::Route)> = route
                .iter()
                .map(|r| acs_capture::turns::parse_route(r).unwrap_or_else(|e| fail(&e)))
                .collect();
            let table_name = if name == "refuse" {
                "refuse".to_string()
            } else {
                table
            };
            let cases = acs_capture::acts::table(&table_name).unwrap_or_else(|e| fail(&e));
            let plan = acs_capture::power::plan(&plan).unwrap_or_else(|e| fail(&e));
            let glyphs = glyphs
                .or_else(|| std::env::var_os("ACSVM_CAPTURE_GLYPHS").map(PathBuf::from))
                .map(|p| acs_capture::glyphs::Table::load(&p).unwrap_or_else(|e| fail(&e)));
            let place = match name.as_str() {
                "move-basic" | "refuse" | "acts" | "weight" | "cast" | "profile-check" | "item" | "drift"
                | "turns" | "mem" => experiment::Place::Map,
                "move-room" => experiment::Place::Room,
                other => fail(&format!("unknown experiment {other}")),
            };
            if from_menu && name != "cast" {
                fail("--from-menu is for the cast experiment");
            }
            let sweep = set_random_state && name == "mem";
            if sweep && first + runs > 256 {
                fail("--set-random-state needs run indices 0..255");
            }
            if set_random_state && !sweep && (!from_menu || first + runs > 256) {
                fail("--set-random-state needs --from-menu and run indices 0..255");
            }
            // Absolute before anything resolves them: the script layer
            // would take a relative one against OUT.
            let abs = |p: &Path| paths::absolute(p).unwrap_or_else(|e| fail(&e));
            let (snapshot, disk, out) = (abs(&snapshot), abs(&disk), abs(&out));
            paths::outside_repo(&out).unwrap_or_else(|e| fail(&e));
            std::fs::create_dir_all(&out).unwrap_or_else(|e| fail(&format!("{}: {e}", out.display())));
            if jobs > 1 {
                let args: Vec<String> = std::env::args().skip(1).collect();
                acs_capture::jobs::run(&args, &disk, &out, first, runs, jobs).unwrap_or_else(|e| fail(&e));
                write_summary(&out, speed);
                return;
            }
            let file = std::fs::File::create(out.join("runs.jsonl"))
                .unwrap_or_else(|e| fail(&format!("runs.jsonl: {e}")));
            let opts = Options {
                drive8: Some(disk),
                ..Options::default()
            };
            let vice = Vice::start(&opts).unwrap_or_else(|e| fail(&e.to_string()));
            let mut s = Session::new(vice, out.clone());
            // From here every error drops the session (VICE quits) before
            // exiting: process::exit skips destructors.
            let result = (|| -> Result<(), String> {
                let mut r = experiment::Runner {
                    s: &mut s,
                    snapshot,
                    scen: scenario::MoveBasic::default(),
                    place,
                    out: file,
                    glyphs,
                    reset_drive,
                };
                r.check_drive()?;
                if from_menu {
                    r.prepare_cast_menu(&out.join("menu.vsf"))?;
                }
                let mut timer = RunTimer::new(&out, &r.s.vice.mon.stats)?;
                let mut result = Ok(());
                'outer: for run in first..first + runs {
                    timer.start(&r.s.vice.mon.stats);
                    // Jitter: a different number of idle instructions before each
                    // run moves the machine's noise sources (docs/capture.md 4.3).
                    let jitter = (run as u64 * jitter_step) % jitter_range;
                    if matches!(name.as_str(), "profile-check" | "item" | "drift" | "turns") {
                        let names: Vec<&str> = players.split(',').map(str::trim).collect();
                        let enter: Vec<&str> = match &enter {
                            Some(e) => e.split(',').map(str::trim).collect(),
                            None => names.clone(),
                        };
                        result = match name.as_str() {
                            "item" => r.item_run(run, jitter),
                            "turns" => r.turns_run(
                                run,
                                jitter,
                                &acs_capture::turns::TurnsSetup {
                                    players: names.clone(),
                                    enter: enter.clone(),
                                    routes: routes.clone(),
                                    peek: peek.clone(),
                                },
                                turns,
                            ),
                            "drift" => r.drift_run(run, jitter, &plan, turns, walk),
                            _ => r.profile_check(run, jitter),
                        };
                        if result.is_err() {
                            break 'outer;
                        }
                        timer.done(run, &r.s.vice.mon.stats);
                        continue;
                    }
                    if name == "mem" {
                        let state = sweep.then_some(run as u8);
                        let setup = acs_capture::memwatch::MemSetup {
                            sets: sets.clone(),
                            watch: watch.clone(),
                            limit: run_for,
                            until_refill,
                            draws,
                            answer: answer
                                .as_ref()
                                .map(|a| a.split(',').map(str::to_string).collect()),
                            push: push.clone(),
                            death_f1,
                            ram,
                            answer_text: answer_text.clone(),
                            end_dump,
                        };
                        result = r.mem_run(run, state, &setup);
                        if result.is_err() {
                            break 'outer;
                        }
                        timer.done(run, &r.s.vice.mon.stats);
                        continue;
                    }
                    if name == "cast" {
                        let state = set_random_state.then_some(run as u8);
                        result = r.cast_run(run, jitter, from_menu, state);
                        if result.is_err() {
                            break 'outer;
                        }
                        timer.done(run, &r.s.vice.mon.stats);
                        continue;
                    }
                    if name == "weight" {
                        result = r.weight_run(run, jitter, weight_items);
                        if result.is_err() {
                            break 'outer;
                        }
                        timer.done(run, &r.s.vice.mon.stats);
                        continue;
                    }
                    if name == "refuse" || name == "acts" {
                        for (case, acts) in cases.iter() {
                            result = r.case_run(run, jitter, &table_name, case, acts);
                            if result.is_err() {
                                break 'outer;
                            }
                        }
                        timer.done(run, &r.s.vice.mon.stats);
                        continue;
                    }
                    for dir in experiment::DIRS {
                        result = r.direction(run, jitter, dir);
                        if result.is_err() {
                            break 'outer;
                        }
                    }
                    result = r
                        .steps_per_turn(run, jitter)
                        .and_then(|_| r.idle_drain(run, jitter));
                    if result.is_err() {
                        break;
                    }
                    timer.done(run, &r.s.vice.mon.stats);
                }
                timer.total(&r.s.vice.mon.stats);
                result
            })();
            drop(s);
            if let Err(e) = result {
                fail(&e);
            }
            write_summary(&out, speed);
        }
        Cmd::Summarize { runs, speed } => {
            let summary = experiment::summarize(&runs, speed).unwrap_or_else(|e| fail(&e.to_string()));
            println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());
        }
        Cmd::Glyphs {
            action,
            shots,
            glyphs,
            profile,
        } => {
            use acs_capture::glyphs as g;
            let path = glyphs
                .or_else(|| std::env::var_os("ACSVM_CAPTURE_GLYPHS").map(PathBuf::from))
                .unwrap_or_else(|| fail("no glyph table: --glyphs or ACSVM_CAPTURE_GLYPHS"));
            if action == "learn" {
                paths::outside_repo(&path).unwrap_or_else(|e| fail(&e));
                paths::outside_repo(&path.with_extension("art.txt")).unwrap_or_else(|e| fail(&e));
            }
            let mut table = if action == "learn" && !path.exists() {
                g::Table::default()
            } else {
                g::Table::load(&path).unwrap_or_else(|e| fail(&e))
            };
            let screens: Vec<(PathBuf, g::Screen)> = shots
                .into_iter()
                .map(|p| {
                    let s = g::Screen::from_png(&p, &[g::INK], &g::MASK).unwrap_or_else(|e| fail(&e));
                    (p, s)
                })
                .collect();
            match action.as_str() {
                "learn" => {
                    for (p, s) in &screens {
                        let added = g::learn(s, &mut table);
                        println!("{}: {} new", p.display(), added.len());
                    }
                    std::fs::write(&path, table.to_text()).unwrap_or_else(|e| fail(&e.to_string()));
                    // Text art of every glyph, for labelling by eye.
                    let mut art = String::new();
                    for (i, (bits, label)) in table.glyphs.iter().enumerate() {
                        art.push_str(&format!(
                            "{i} {bits:016X} {}
",
                            label.as_deref().unwrap_or("?")
                        ));
                        art.push_str(&g::art(*bits));
                    }
                    let art_path = path.with_extension("art.txt");
                    std::fs::write(&art_path, art).unwrap_or_else(|e| fail(&e.to_string()));
                    println!(
                        "{} glyphs in {}; art in {}",
                        table.glyphs.len(),
                        path.display(),
                        art_path.display()
                    );
                }
                "read" => {
                    for (p, s) in &screens {
                        let text = g::read(s, &table);
                        println!(
                            "== {} (grid {:?}, doubtful {:?})",
                            p.display(),
                            text.grid,
                            text.doubtful
                        );
                        for l in &text.lines {
                            println!("|{l}");
                        }
                        if profile {
                            let stats = g::profile(&text);
                            println!("{}", serde_json::to_string(&stats).unwrap_or_default());
                        }
                    }
                }
                other => fail(&format!("glyphs {other}: learn or read")),
            }
        }
        Cmd::Snap {
            moment,
            snapshot,
            disk,
            out,
            walk,
            bar_left,
            plan,
            reset_drive,
        } => {
            let m = acs_capture::snap::Moment::parse(&moment).unwrap_or_else(|e| fail(&e));
            let plan = acs_capture::power::plan(&plan).unwrap_or_else(|e| fail(&e));
            let abs = |p: &Path| paths::absolute(p).unwrap_or_else(|e| fail(&e));
            let (snapshot, disk, out) = (abs(&snapshot), abs(&disk), abs(&out));
            paths::outside_repo(&out).unwrap_or_else(|e| fail(&e));
            if paths::same_file(&out, &snapshot) {
                fail(&format!(
                    "{}: the output would overwrite the snapshot",
                    out.display()
                ));
            }
            let dir = out.parent().map(Path::to_path_buf).unwrap_or_default();
            std::fs::create_dir_all(&dir).unwrap_or_else(|e| fail(&format!("{}: {e}", dir.display())));
            let log = std::fs::File::create(out.with_extension("jsonl"))
                .unwrap_or_else(|e| fail(&format!("log: {e}")));
            let opts = Options {
                drive8: Some(disk),
                ..Options::default()
            };
            let vice = Vice::start(&opts).unwrap_or_else(|e| fail(&e.to_string()));
            let mut s = Session::new(vice, dir.clone());
            let result = (|| -> Result<String, String> {
                let mut r = experiment::Runner {
                    s: &mut s,
                    snapshot,
                    scen: scenario::MoveBasic::default(),
                    place: experiment::Place::Map,
                    out: log,
                    glyphs: None,
                    reset_drive,
                };
                r.check_drive()?;
                r.snap(m, &plan, walk, bar_left, &out)
            })();
            // Shut VICE down before exiting: process::exit skips destructors.
            drop(s);
            match result {
                Ok(note) => println!("wrote {}: {note}", out.display()),
                Err(e) => fail(&e),
            }
        }
        Cmd::Script {
            script,
            out,
            boot,
            disk,
            snapshot,
            visible,
            vars,
        } => {
            let mut text = if script.as_os_str() == "-" {
                std::io::read_to_string(std::io::stdin()).expect("stdin")
            } else {
                std::fs::read_to_string(&script).expect("script file")
            };
            for v in &vars {
                let (k, val) = v.split_once('=').unwrap_or_else(|| fail("--var NAME=VALUE"));
                text = text.replace(&format!("${{{k}}}"), &val.replace('\\', "/"));
            }
            let abs = |p: &Path| paths::absolute(p).unwrap_or_else(|e| fail(&e));
            let out = abs(&out);
            paths::outside_repo(&out).unwrap_or_else(|e| fail(&e));
            let (boot, disk, snapshot) = (
                boot.as_deref().map(abs),
                disk.as_deref().map(abs),
                snapshot.as_deref().map(abs),
            );
            std::fs::create_dir_all(&out).unwrap_or_else(|e| fail(&format!("{}: {e}", out.display())));
            let opts = Options {
                drive8: boot.clone().or(disk),
                autostart: boot.is_some(),
                visible,
                ..Options::default()
            };
            let vice = Vice::start(&opts).unwrap_or_else(|e| fail(&e.to_string()));
            let mut s = Session::new(vice, out);
            match s.vice.mon.vice_version() {
                Ok(v) => println!("VICE {v}"),
                Err(e) => {
                    drop(s);
                    fail(&e.to_string())
                }
            }
            if let Some(snap) = snapshot {
                // Restored as given (absolute), not through a script line,
                // which would resolve it against OUT and cut it at a '#'.
                match s.undump(&snap) {
                    Ok(pc) => println!("restored {} (pc {pc:#06x})", snap.display()),
                    Err(e) => {
                        eprintln!("undump {}: {e}", snap.display());
                        drop(s);
                        std::process::exit(1);
                    }
                }
            }
            let started = std::time::Instant::now();
            let mut failed = false;
            for line in text.lines() {
                let r = s.line(line);
                failed = r.is_err();
                report(line, r);
                if failed {
                    break;
                }
            }
            // Shut VICE down before exiting: process::exit skips destructors.
            drop(s);
            if failed {
                std::process::exit(1);
            }
            println!("done in {:.1}s", started.elapsed().as_secs_f64());
        }
    }
}

fn report(line: &str, r: Result<String, String>) {
    match r {
        Ok(note) if note.is_empty() => {}
        Ok(note) => println!("{note}"),
        Err(e) => eprintln!("{}: {e}", line.trim()),
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("acs-capture: {msg}");
    std::process::exit(1)
}
