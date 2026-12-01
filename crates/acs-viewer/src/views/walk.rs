// SPDX-License-Identifier: GPL-3.0-or-later

//! Play mode: a player moved by the keyboard through the rules engine.
//!
//! All rules live in `acs-engine`; this view only turns keys and buttons into
//! commands, draws where the engine says the player is, shows what it
//! carries, and lists the engine's events in a message log. It also keeps
//! the game as it stood at the engine's save points (creatures 2.2.7), so
//! a death can be undone the original's way.

use super::*;
use acs_core::model::{Alignment, Creature, MagicDefense, PictureId, ThingKind};
use acs_core::reflow::Shown;
use acs_core::scene::{self, RoomScene};
use acs_engine::characters::{Mark, Rating};
use acs_engine::creatures as cr;
use acs_engine::inventory::{self, GOLD};
use acs_engine::view::FireMenu;
use acs_engine::{
    describe, Command, Dir, Event, Game, Location, Newcomer, Player, Rules, SaveFile, Stat, Who,
};
use egui::{Key, Modifiers, RichText};

#[path = "store.rs"]
mod store;

#[path = "newchar.rs"]
mod newchar;
pub use newchar::{show_new_character, NewCharacter};

/// The world map window the original shows: 15 wide, 10 high.
const MAP_VIEW: (u8, u8) = (15, 10);
/// Log lines kept.
const LOG_MAX: usize = 500;
/// The real-time drain (movement 2.4): frames of idle time per step of the
/// bar, the turn's extra frames before the first, and the PAL C64's frame
/// rate.
const DRAIN_FRAMES: f64 = 354.0;
const DRAIN_FIRST: f64 = 17.0;
const PAL_HZ: f64 = 50.125;
/// Longest frame the drain clock counts, so a stall doesn't drain a turn.
const DRAIN_DT_MAX: f64 = 0.25;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Turn,
    Step,
    Note,
    Block,
    Door,
    Spell,
    Item,
    Creature,
    Foe,
    /// A long message: the designer's text, shown in full. `lines`: a
    /// Classic one laid out as a picture or table, its stored lines kept
    /// (`acs_core::reflow`); every other wraps to the log.
    Message {
        lines: bool,
    },
}

impl Kind {
    /// The log filter's group (client 3): `None` for a long message, which
    /// always shows.
    fn group(self) -> Option<usize> {
        Some(match self {
            Kind::Turn | Kind::Step => 0,
            Kind::Door => 1,
            Kind::Spell => 2,
            Kind::Item => 3,
            Kind::Creature => 4,
            Kind::Foe => 5,
            Kind::Block => 6,
            Kind::Note => 7,
            Kind::Message { .. } => return None,
        })
    }
}

/// What a log line shows with Show more details off (client 3.4): play
/// shows what a player at the original would know, the full line being
/// for designers and testers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plain {
    Same,
    /// Nothing: how a spell works inside, a creature's ratings.
    Hidden,
    /// A shorter line: the chances left out, a spell's message alone.
    Text(String),
}

impl Plain {
    /// The line as shown, `None` for no line.
    fn shown<'a>(&'a self, line: &'a str, details: bool) -> Option<&'a str> {
        match self {
            _ if details => Some(line),
            Plain::Same => Some(line),
            Plain::Hidden => None,
            Plain::Text(t) => Some(t),
        }
    }
}

/// The plain form of `line`, the log line of `e` (client 3.4).
fn plain(e: &Event, line: &str) -> Plain {
    match e {
        // A creature's Life Force and Power, the cue numbers and the
        // spread of a shot: the original shows none of them.
        Event::StatChanged {
            who: Who::Creature { .. },
            ..
        }
        | Event::Music { .. }
        | Event::Shot { .. }
        // A creature turned by a spell or a theft: its new alignment and
        // setting, which the board and the panel hide too (client 3.4).
        | Event::CreatureTurned { .. } => Plain::Hidden,
        // What set off which spell: only its message, if it has one.
        Event::SpellTriggered { message, .. } => match message {
            Some(m) => Plain::Text(acs_engine::quoted(m.trim())),
            None => Plain::Hidden,
        },
        // The chance of a blow, a dodge or a cast.
        Event::Blow { .. } | Event::Dodged { .. } | Event::MissileHit { .. } | Event::SpellCast { .. } => {
            without_paren(line, |p| p.contains('%'))
        }
        // A creature's moves: its Speed.
        Event::CreatureTurn { .. } => without_paren(line, |p| p.ends_with("moves") || p.ends_with("move")),
        _ => Plain::Same,
    }
}

/// `line` without its last " (...)" whose inside `drop` picks.
fn without_paren(line: &str, drop: impl Fn(&str) -> bool) -> Plain {
    let Some(open) = line.rfind(" (") else {
        return Plain::Same;
    };
    let Some(len) = line[open..].find(')') else {
        return Plain::Same;
    };
    if !drop(&line[open + 2..open + len]) {
        return Plain::Same;
    }
    Plain::Text(format!("{}{}", &line[..open], &line[open + len + 1..]))
}

/// The log filter's groups (client 3), by `Kind::group`.
const LOG_GROUPS: [&str; 8] = [
    "Turns",
    "Doors",
    "Spells",
    "Items",
    "Creatures",
    "Foes",
    "Blocks",
    "Notes",
];

/// Frames the log tries to bring a new message's top into view (client 3).
const JUMP_FRAMES: u8 = 30;

/// Where the message log scrolls to (client 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LogJump {
    /// The line with this number, counted from the first ever logged
    /// (`trimmed` plus its index), to the top, until it is there or for
    /// this many more frames: the panels and the wrap can still settle.
    Top(usize, u8),
    /// The last line, and the log follows new lines again.
    Bottom,
    /// Shown a message's top; the next lines bring the log back down.
    Held,
}

/// An Extended long message as paragraphs (content 3.7): a line break
/// inside one is a space, so the log wraps it to its own width; a blank
/// line still parts two.
pub(crate) fn paragraphs(text: &str) -> String {
    let mut out: Vec<String> = vec![String::new()];
    for line in text.lines().map(str::trim) {
        let p = out.last_mut().expect("never empty");
        if line.is_empty() {
            if !p.is_empty() {
                out.push(String::new());
            }
        } else {
            if !p.is_empty() {
                p.push(' ');
            }
            p.push_str(line);
        }
    }
    out.retain(|p| !p.is_empty());
    out.join(
        "

",
    )
}

/// "1 command", "2 commands".
fn commands(n: usize) -> String {
    format!("{n} command{}", if n == 1 { "" } else { "s" })
}

/// What a target cursor sends (client 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aim {
    /// FIRE with the weapon chosen from the menu (`None`: the one held).
    Fire(Option<u16>),
    Cast(u16),
    Use(u16),
}

impl Aim {
    fn command(self, at: (u8, u8)) -> Command {
        match self {
            Aim::Fire(weapon) => Command::Fire {
                target: Some(at),
                weapon,
            },
            Aim::Cast(thing) => Command::Cast {
                thing,
                target: None,
                at: Some(at),
            },
            Aim::Use(thing) => Command::Use {
                thing,
                target: None,
                at: Some(at),
            },
        }
    }
}

/// Where `to` lies from `from`: in the same room, or both on a map `n`
/// squares each way (the shorter way round where it wraps).
fn offset(from: Location, to: Location, (w, h): (i16, i16), wraps: bool) -> Option<(i16, i16)> {
    let near = |d: i16, n: i16| {
        if wraps && n > 0 {
            let d = d.rem_euclid(n);
            if d > n / 2 {
                d - n
            } else {
                d
            }
        } else {
            d
        }
    };
    match (from, to) {
        (Location::World { x, y }, Location::World { x: tx, y: ty }) => {
            Some((near(tx as i16 - x as i16, w), near(ty as i16 - y as i16, h)))
        }
        (
            Location::Room { region, room, x, y },
            Location::Room {
                region: r2,
                room: m2,
                x: tx,
                y: ty,
            },
        ) if (region, room) == (r2, m2) => Some((tx as i16 - x as i16, ty as i16 - y as i16)),
        _ => None,
    }
}

/// A character retired with Save, kept between sessions with the
/// adventure it was saved in (characters 3.2): offered to other adventures.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedCharacter {
    /// The adventure's fingerprint (`save::fingerprint`) and name.
    pub adventure: String,
    pub adventure_name: String,
    pub player: Player,
}

/// The characters out of play by retiring (characters 7): the ones saved,
/// which the engine has no roster for yet (7.3), so the front end keeps
/// them and offers them back, and the slots retired, saved or destroyed.
/// Built from the game's events, so a loaded game rebuilds it by replay.
#[derive(Debug, Default, Clone)]
struct Roster {
    /// The adventure's own roster as the disk holds it (characters 3.1),
    /// in place order, less those that joined in this game.
    disk: Vec<Player>,
    saved: Vec<Player>,
    /// Slots whose character retired and that no newcomer has taken since.
    gone: Vec<usize>,
    /// A saved character asked back in, joining at the round's end.
    joining: Option<String>,
    /// That character is the disk's (`disk`), not one retired in this game.
    joining_disk: Option<Player>,
    /// A disk character joined since `Walk::apply` last looked.
    joined_disk: bool,
}

impl Roster {
    /// An empty roster for a new game of `adv`: only the disk's own list.
    fn new(adv: &Adventure) -> Roster {
        Roster {
            disk: adv
                .retired_players
                .iter()
                .map(acs_engine::characters::from_roster)
                .collect(),
            ..Roster::default()
        }
    }

    /// Takes in `cmd` and the events it brought, on `game` after them.
    fn note(&mut self, cmd: &Command, game: &Game, events: &[Event]) {
        if let Command::Rejoin { player } = cmd {
            self.joining = Some(player.name.clone());
            self.joining_disk = self.disk.contains(player).then(|| player.as_ref().clone());
        }
        for e in events {
            match e {
                Event::Retired { player, saved, .. } => {
                    if !self.gone.contains(player) {
                        self.gone.push(*player);
                    }
                    if let Some(p) = saved {
                        self.saved.push(p.as_ref().clone());
                    }
                }
                Event::PlayerAdded { player, .. } => {
                    self.gone.retain(|s| s != player);
                    // The round's one add: the saved character, or
                    // someone added first that round (characters 6.4).
                    let name = game.players().get(*player).map(|p| p.name.as_str());
                    if name.is_some() && self.joining.take().as_deref() == name {
                        // 3.1: choosing it clears it from the list.
                        if let Some(d) = self.joining_disk.take() {
                            self.disk.retain(|p| *p != d);
                            self.joined_disk = true;
                        } else if let Some(i) = self.saved.iter().position(|p| Some(p.name.as_str()) == name)
                        {
                            self.saved.remove(i);
                        }
                    }
                }
                // Refused, or dropped by a restore (characters 7.1).
                Event::AddRefused | Event::Restored { .. } => {
                    self.joining = None;
                    self.joining_disk = None;
                }
                _ => {}
            }
        }
    }

    /// The roster of a game played up to now: its commands replayed from
    /// the start, the tool placements where they were made.
    fn of(game: &Game) -> Roster {
        let (mut g, ev) = Game::new(
            game.adventure().clone(),
            game.seed(),
            game.rules(),
            game.first_player().clone(),
        );
        let mut r = Roster::new(game.adventure());
        r.note(&Command::Wait, &g, &ev);
        let mut places = game.placements().iter().peekable();
        for (i, cmd) in game.log().iter().enumerate() {
            while let Some(p) = places.next_if(|p| p.after == i) {
                g.place(p.player, p.at);
            }
            let ev = g.apply(cmd.clone());
            r.note(cmd, &g, &ev);
        }
        r
    }
}

pub struct Walk {
    pub game: Game,
    /// The log: each line's kind, its full text and what it shows with
    /// Show more details off (client 3.4).
    log: Vec<(Kind, String, Plain)>,
    /// Where the log scrolls next frame (client 3): a new long message's
    /// first line to the top, so its title is read first, then back to
    /// the bottom with the next lines.
    log_jump: Option<LogJump>,
    /// A drop waiting for its square: the next direction key (or Space for
    /// the player's own square) sends it; Escape cancels.
    pending_drop: Option<u16>,
    /// Pieces per gold drop.
    gold_amount: u16,
    /// A target cursor: FIRE's (combat 8.8.3) or a cast's or use's at a
    /// square (client 4), and the square under it. Direction keys or the
    /// mouse move it, Space, Enter or a click sends it, Escape cancels.
    pending_aim: Option<(Aim, (u8, u8))>,
    /// The last input was a touch: the on-screen pad shows (client 4).
    pub touch: bool,
    /// Play Music cues not yet played (client 6).
    cues: Vec<u8>,
    /// Log lines dropped from the front, and lines ever logged that the
    /// screen reader region has had (client 7).
    trimmed: usize,
    announced: usize,
    /// Resumes from the last save, for [`Walk::mark`].
    resumes: u32,
    /// Characters out of play by retiring, and the ones saved.
    roster: Roster,
    /// The store screen: where the player stands on it, what it says.
    screen: store::Screen,
    /// Options > Simplify shops: the store is a list, not its screen.
    pub simple_shops: bool,
    /// The adventure's words, to join a Classic long message's lines.
    reflow: acs_core::reflow::Reflow,
    /// Restart (with these rules) waits for a yes: it ends this game.
    confirm: Option<Rules>,
    /// Resume from last save waits for a yes while the current player
    /// lives: what has been played since the save is lost.
    confirm_resume: bool,
    /// The held direction keys' repeat clock (client 4).
    keys: KeyRepeat,
    /// The game at the engine's last save point (`Game::save_point`), and
    /// at the one before it: after a death in a round that also saved, the
    /// button restores the earlier one (`Game::restore_point`).
    save: Game,
    older: Game,
    /// Characters saved in other adventures, offered by Add Someone
    /// (characters 3.2; the viewer's kept list), and the one that joined,
    /// for the list to drop (3.4).
    pub others: Vec<SavedCharacter>,
    /// Names of characters of this adventure that came back by Rejoin,
    /// for the kept list to drop (3.1: choosing one clears it).
    rejoined: Vec<String>,
    pending_other: Option<SavedCharacter>,
    joined_other: Option<SavedCharacter>,
    /// The adventure's fingerprint, worked out once.
    print: std::cell::OnceCell<String>,
    /// The end screen was put aside (winning 4.6).
    ending_closed: bool,
    /// The win was counted (client 11), once a game.
    win_counted: bool,
    /// The log filter (client 3): the groups hidden, by `Kind::group`.
    log_hidden: [bool; LOG_GROUPS.len()],
    /// The name typed and picture chosen for the next "Add Someone".
    new_name: String,
    new_picture: Option<PictureId>,
    /// Idle seconds this turn, and the steps they have drained so far.
    idle: f64,
    drained: u32,
}

impl Walk {
    pub fn new(adv: &Adventure, seed: u64, rules: Rules) -> Self {
        Walk::create(adv, seed, rules, "PLAYER 1", None)
    }

    /// A game whose first character, rolled like any other (characters
    /// 1), is named `name` and has `picture` (characters 2.4).
    pub fn create(adv: &Adventure, seed: u64, rules: Rules, name: &str, picture: Option<PictureId>) -> Self {
        crate::count::event("play/new");
        let first = Newcomer::Create {
            create: name.into(),
            picture,
        };
        let (game, ev) = Game::new(adv.clone(), seed, rules, first);
        let mut w = Walk::with(game.clone(), game);
        w.roster.note(&Command::Wait, &w.game, &ev);
        // The seed is under Game options, not here (client 7.3).
        w.note("Arrows or WASD move, Space rests; Help > How to play has the full controls.".into());
        w.record(&ev);
        w
    }

    fn with(game: Game, save: Game) -> Self {
        let reflow = acs_core::reflow::Reflow::new(game.adventure());
        let roster = Roster::new(game.adventure());
        Walk {
            game,
            older: save.clone(),
            save,
            log: Vec::new(),
            log_jump: None,
            pending_drop: None,
            gold_amount: 1,
            pending_aim: None,
            touch: false,
            cues: Vec::new(),
            trimmed: 0,
            announced: 0,
            resumes: 0,
            roster,
            reflow,
            screen: store::Screen::default(),
            simple_shops: false,
            confirm: None,
            confirm_resume: false,
            keys: KeyRepeat::default(),
            others: Vec::new(),
            log_hidden: [false; LOG_GROUPS.len()],
            ending_closed: false,
            win_counted: false,
            rejoined: Vec::new(),
            pending_other: None,
            joined_other: None,
            print: std::cell::OnceCell::new(),
            new_name: String::new(),
            new_picture: None,
            idle: 0.0,
            drained: 0,
        }
    }

    /// Idle seconds at which the next step drains (movement 2.4).
    fn next_drain(&self) -> f64 {
        (DRAIN_FIRST + DRAIN_FRAMES * f64::from(self.drained + 1)) / PAL_HZ
    }

    /// The share of the next step already drained, 0 to 1.
    fn drain_part(&self) -> f64 {
        let start = if self.drained == 0 {
            0.0
        } else {
            (DRAIN_FIRST + DRAIN_FRAMES * f64::from(self.drained)) / PAL_HZ
        };
        ((self.idle - start) / (self.next_drain() - start)).clamp(0.0, 1.0)
    }

    /// Runs the drain clock for `dt` seconds: an `Idle` for each step that
    /// runs out. Returns the seconds until the next one.
    fn drain(&mut self, dt: f64) -> f64 {
        self.idle += dt.min(DRAIN_DT_MAX);
        while self.idle >= self.next_drain() && !self.game.is_over() {
            let turn = self.game.log().len();
            self.drained += 1;
            self.apply(Command::Idle);
            // A new turn (record() resets the clock) or nothing happened.
            if self.drained == 0 || self.game.log().len() == turn {
                break;
            }
        }
        (self.next_drain() - self.idle).max(0.0)
    }

    /// A walk from a save file's text (docs/saves.md), replayed over `adv`.
    pub fn from_save(adv: &Adventure, text: &str) -> Result<Self, String> {
        let save = SaveFile::from_json(text).map_err(|e| e.to_string())?;
        let r = save.restore(adv).map_err(|e| e.to_string())?;
        let mut w = Walk::with(r.game, r.autosave);
        // A save made after the win isn't counted again (client 11).
        w.win_counted = w.game.won().is_some();
        // The saved characters aren't in the file: the replay finds them.
        w.roster = Roster::of(&w.game);
        w.note(format!(
            "Loaded a save: seed {}, {} replayed, the autosave after {}.",
            save.seed,
            commands(save.commands.len()),
            commands(save.autosave)
        ));
        if r.adventure_changed {
            w.log.push((
                Kind::Foe,
                "Warning: this adventure's data differs from the one the save was made with \
                 (another copy, or a decoder change)."
                    .into(),
                Plain::Same,
            ));
        }
        if r.diverged {
            w.log.push((
                Kind::Foe,
                "Warning: the replay came out differently from the saved game \
                 (the rules have changed since it was saved)."
                    .into(),
                Plain::Same,
            ));
        }
        let p = w.game.current_player();
        let line = format!("{}'s turn, {}.", p.name, place_name(&w.game, p.at));
        w.note(line);
        // A replay's cues are not played (client 6), nor its lines read.
        w.cues.clear();
        w.take_unannounced(true);
        Ok(w)
    }

    /// The adventure's fingerprint (`save::fingerprint`).
    pub fn fingerprint(&self) -> &str {
        self.print
            .get_or_init(|| acs_engine::save::fingerprint(self.game.adventure()))
    }

    /// This game's characters retired with Save (characters 3.1).
    pub fn saved_characters(&self) -> &[Player] {
        &self.roster.saved
    }

    /// Asks a character from another adventure in (characters 3.2, 3.3):
    /// `AddPlayer` with what it keeps, the picture chosen for newcomers.
    /// One saved in an earlier game of this adventure comes back as saved
    /// (3.1, `Rejoin`).
    fn add_other(&mut self, c: SavedCharacter) {
        // The round takes only its first add (characters 6.4).
        if self.game.pending_add().is_some() {
            return;
        }
        let cmd = if c.adventure == self.fingerprint() {
            Command::Rejoin {
                player: Box::new(c.player.clone()),
            }
        } else {
            let setup = acs_engine::characters::from_another_adventure(&c.player, self.new_picture);
            self.new_picture = None;
            Command::AddPlayer { setup }
        };
        self.pending_other = Some(c);
        self.apply(cmd);
    }

    /// A pending character from another adventure joined, or its add was
    /// refused or undone.
    fn note_other(&mut self, events: &[Event]) {
        let Some(name) = self.pending_other.as_ref().map(|c| c.player.name.clone()) else {
            return;
        };
        for e in events {
            match e {
                Event::PlayerAdded { player, .. }
                    if self.game.players().get(*player).is_some_and(|p| p.name == name) =>
                {
                    self.joined_other = self.pending_other.take();
                    let joined = self.joined_other.clone();
                    self.others.retain(|k| Some(k) != joined.as_ref());
                }
                // Someone else was the round's one add (characters 6.4):
                // this one was dropped.
                Event::PlayerAdded { .. } | Event::AddRefused | Event::Restored { .. } => {
                    self.pending_other = None
                }
                _ => {}
            }
        }
    }

    /// Characters of this adventure back in by Rejoin since last asked.
    pub fn take_rejoined(&mut self) -> Vec<String> {
        std::mem::take(&mut self.rejoined)
    }

    /// A character from another adventure that joined since last asked.
    pub fn take_joined_other(&mut self) -> Option<SavedCharacter> {
        self.joined_other.take()
    }

    /// The seed, the number of commands played and the resumes: what
    /// changes when the game moves on, starts again or goes back to a
    /// save (a resume can land on the same number of commands as the
    /// death it undoes).
    pub fn mark(&self) -> (u64, usize, u32) {
        (self.game.seed(), self.game.log().len(), self.resumes)
    }

    /// Says in the log that this is the game kept from last time.
    pub fn note_kept(&mut self) {
        // The save's own line (seed, commands replayed) is for a file the
        // player chose to load, not for picking up the kept game.
        self.log
            .retain(|(_, line, _)| !line.starts_with("Loaded a save:"));
        // The log is shorter by that line: the note after it is new.
        self.announced = self.announced.min(self.trimmed + self.log.len());
        self.note(
            "Picked up where you left off: the last game is kept on this machine. Restart, under Game options, starts a new one."
                .into(),
        );
    }

    /// The save file of this walk: a file name for it and its text.
    pub fn save_file(&self, original: &Adventure) -> (String, String) {
        let text = SaveFile::new(&self.game, original, self.restore_target()).to_json();
        let stem: String = original
            .name
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let stem = stem.trim_matches('-');
        let stem = if stem.is_empty() { "game" } else { stem };
        (format!("{stem}.acsave.json"), text)
    }

    /// A `Cast`/`Use` target written as creature slot `S` of region 0 (the
    /// `--walk` form) means that slot in the current player's region.
    pub fn apply(&mut self, cmd: Command) {
        self.apply_events(cmd);
    }

    /// As `apply`, giving back the command's events.
    fn apply_events(&mut self, mut cmd: Command) -> Vec<Event> {
        if let Command::Cast { target, .. } | Command::Use { target, .. } = &mut cmd {
            if let Some(Who::Creature { region: r @ 0, .. }) = target {
                *r = self.game.current_player().at.region();
            }
        }
        // A waiting drop or cursor was asked for this moment: anything
        // else the player sends drops it (the drain's Idle is the clock,
        // not the player, and keeps it while the turn lasts).
        if cmd != Command::Idle {
            self.cancel();
        }
        let names: Vec<String> = self.game.players().iter().map(|p| p.name.clone()).collect();
        let was_over = self.game.is_over();
        let ev = self.game.apply(cmd.clone());
        let joining = self.roster.joining.clone().or(match &cmd {
            Command::Rejoin { player } => Some(player.name.clone()),
            _ => None,
        });
        self.roster.note(&cmd, &self.game, &ev);
        // The disk's own characters are not on the kept list.
        let from_disk = std::mem::take(&mut self.roster.joined_disk);
        if let Some(name) = joining.filter(|_| self.roster.joining.is_none() && !from_disk) {
            let added = ev.iter().any(|e| {
                matches!(e, Event::PlayerAdded { player, .. }
                    if self.game.players().get(*player).is_some_and(|p| p.name == name))
            });
            if added {
                self.rejoined.push(name);
            }
        }
        self.note_other(&ev);
        if !was_over && self.game.is_over() {
            // Nobody is left: the engine has cleared every player's record
            // (magic 7.4), so the log names them from before the command.
            let mut named = self.game.clone();
            for (i, n) in names.into_iter().enumerate() {
                named.set_name(i, n);
            }
            self.record_in(&named, &ev);
        } else {
            self.record(&ev);
        }
        // The engine saved during this command: keep the game as it is now.
        let point = self.game.save_point();
        if point == self.game.log().len() && point != self.save.log().len() {
            self.older = std::mem::replace(&mut self.save, self.game.clone());
        }
        ev
    }

    /// The game restoring goes back to now: the kept game at the engine's
    /// restore point (a save loaded from an older file keeps its own).
    fn restore_target(&self) -> &Game {
        let point = self.game.restore_point();
        if point != self.save.log().len() && point == self.older.log().len() {
            &self.older
        } else {
            &self.save
        }
    }

    /// Tool shortcut: the player stands at `at` (not a command, so not in
    /// the replay log); the autosave starts from there.
    pub fn place(&mut self, at: Location) {
        self.game.place(self.game.current(), at);
        self.save = self.game.clone();
        self.older = self.game.clone();
        self.note("Placed by --place (a tool shortcut, not replayed).".into());
    }

    /// Back to the last autosave (after a death, as in the original).
    /// The engine's button (`Command::Restore`) on the kept game.
    fn resume(&mut self) {
        self.resumes += 1;
        self.game = self.restore_target().clone();
        self.cancel();
        self.note("Resumed from the last save.".into());
        let ev = self.game.apply(Command::Restore);
        self.save = self.game.clone();
        self.older = self.game.clone();
        // The game went back past retirements and joins the roster heard
        // of: rebuilt by replay, as a load does; a waiting add is gone
        // with the round it was asked in (characters 7.1).
        self.roster = Roster::of(&self.game);
        self.pending_other = None;
        self.confirm_resume = false;
        self.record(&ev);
    }

    /// While a drop is pending, a direction key or Wait sends the drop;
    /// while FIRE's cursor is up, a direction key moves it inside the
    /// room's walls and Wait fires.
    fn key(&mut self, cmd: Command) {
        // On the store screen the stick walks the aisles and Wait is the
        // button (stores 3.5); the engine sees only what is bought or sold.
        if self.screen_open() {
            match cmd {
                Command::Move { dir } => self.store_ask(store::Ask::Push(dir)),
                Command::Wait => self.store_ask(store::Ask::Button),
                other => self.apply(other),
            }
            return;
        }
        if let Some((aim, (x, y))) = self.pending_aim {
            match cmd {
                Command::Move { dir } => {
                    let (w, h) = self.room_size();
                    let (dx, dy) = dir.delta();
                    let nx = (x as i16 + dx as i16).clamp(1, (w as i16 - 2).max(1)) as u8;
                    let ny = (y as i16 + dy as i16).clamp(1, (h as i16 - 2).max(1)) as u8;
                    self.pending_aim = Some((aim, (nx, ny)));
                }
                _ => {
                    self.pending_aim = None;
                    self.apply(aim.command((x, y)));
                }
            }
            return;
        }
        let Some(thing) = self.pending_drop.take() else {
            self.apply(cmd);
            return;
        };
        let dir = match cmd {
            Command::Move { dir } => Some(dir),
            _ => None,
        };
        self.apply(if thing == GOLD {
            Command::DropGold {
                amount: self.gold_amount,
                dir,
            }
        } else {
            Command::Drop { thing, dir }
        });
    }

    /// The width and height of the current player's room (1 x 1 on the map).
    fn room_size(&self) -> (u8, u8) {
        let Location::Room { region, room, .. } = self.game.current_player().at else {
            return (1, 1);
        };
        self.game
            .region(region)
            .and_then(|r| r.rooms.get(room as usize))
            .map_or((1, 1), |r| (r.width, r.height))
    }

    /// FIRE (combat 8.8): holding a missile weapon, or with `weapon` chosen
    /// from the menu, the cursor comes up on the player's square; on the
    /// map, or with NONE chosen, the command goes at once.
    fn start_fire(&mut self, weapon: Option<u16>, aim: bool) {
        if !(aim && self.start_aim(Aim::Fire(weapon))) {
            self.apply(Command::Fire { target: None, weapon });
        }
    }

    /// Raises the target cursor on the player's square; false on the map,
    /// where there is no square to aim at.
    fn start_aim(&mut self, aim: Aim) -> bool {
        let Location::Room { x, y, .. } = self.game.current_player().at else {
            return false;
        };
        self.pending_drop = None;
        self.pending_aim = Some((aim, (x, y)));
        true
    }

    /// Escape: drops the waiting drop or cursor.
    fn cancel(&mut self) {
        self.pending_drop = None;
        self.pending_aim = None;
    }

    /// The log lines since the last call, for the screen reader region
    /// (client 7).
    /// `details`: Show more details (client 3.4), as the log shows them.
    pub fn take_unannounced(&mut self, details: bool) -> Vec<String> {
        let start = self.announced.saturating_sub(self.trimmed).min(self.log.len());
        self.announced = self.trimmed + self.log.len();
        self.log[start..]
            .iter()
            .filter_map(|(_, l, p)| p.shown(l, details).map(str::to_string))
            .collect()
    }

    /// The Play Music cues since the last call (client 6).
    pub fn take_cues(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.cues)
    }

    /// FIRE goes without a menu: on the map, or holding a missile weapon.
    /// The engine's answer (`Game::fire_menu`); never on the store screen,
    /// which takes only its own keys (client 4.1).
    fn fire_ready(&self) -> bool {
        !self.screen_open()
            && matches!(
                self.game.fire_menu(self.game.current()),
                FireMenu::Map | FireMenu::Held
            )
    }

    /// Whether a direction may be diagonal now: Diagonal moves on, or a
    /// target cursor up, which moves diagonally either way (client 4).
    /// A gamepad's stick snaps to four directions otherwise.
    pub fn diagonals_allowed(&self) -> bool {
        self.game.rules().diagonals || self.pending_aim.is_some()
    }

    /// Whether a drop or a cursor waits.
    fn waiting(&self) -> bool {
        self.pending_drop.is_some() || self.pending_aim.is_some()
    }

    /// The square `(x, y)` of the current room is inside its walls.
    fn inside(&self, x: u8, y: u8) -> bool {
        let (w, h) = self.room_size();
        (1..w.saturating_sub(1)).contains(&x) && (1..h.saturating_sub(1)).contains(&y)
    }

    /// The pointer is over `at` with a cursor up: the cursor follows it
    /// onto inside squares (client 4).
    fn hover(&mut self, at: Location) {
        if let (Some((aim, _)), Location::Room { x, y, .. }) = (self.pending_aim, at) {
            if self.offset(at).is_some() && self.inside(x, y) {
                self.pending_aim = Some((aim, (x, y)));
            }
        }
    }

    /// A click or tap on the board square `at` (client 4).
    pub fn click(&mut self, at: Location) {
        let Some((dx, dy)) = self.offset(at) else {
            return;
        };
        if let Some((aim, _)) = self.pending_aim {
            if let Location::Room { x, y, .. } = at {
                if self.inside(x, y) {
                    self.pending_aim = None;
                    self.apply(aim.command((x, y)));
                }
            }
            return;
        }
        if (dx, dy) == (0, 0) {
            if self.pending_drop.is_some() {
                self.key(Command::Wait);
            }
            return;
        }
        let step = i8::try_from(dx).ok().zip(i8::try_from(dy).ok());
        if let Some(dir) = step.and_then(|(a, b)| Dir::from_delta(a, b)) {
            self.key(Command::Move { dir });
        }
    }

    /// Where `at` lies from the current player, if it is in the same room
    /// or both are on the map (across the wraparound where it wraps).
    fn offset(&self, at: Location) -> Option<(i16, i16)> {
        let world = &self.game.adventure().world;
        offset(self.game.current_player().at, at, map_size(world), world.wraps)
    }

    fn note(&mut self, s: String) {
        self.log.push((Kind::Note, s, Plain::Same));
    }

    fn record(&mut self, events: &[Event]) {
        let lines = events.iter().map(|e| describe(&self.game, e)).collect();
        self.record_lines(events, lines);
    }

    /// As `record`, with the log lines written against `game`.
    fn record_in(&mut self, game: &Game, events: &[Event]) {
        let lines = events.iter().map(|e| describe(game, e)).collect();
        self.record_lines(events, lines);
    }

    fn record_lines(&mut self, events: &[Event], lines: Vec<String>) {
        let before = self.trimmed + self.log.len();
        let mut message = None;
        let extended = self.game.adventure().profile == acs_core::Profile::Extended;
        for (e, mut line) in events.iter().zip(lines) {
            // A weapon going back into the stock of a region with no store
            // means nothing to the player (client 3).
            if let Event::Restocked { region, .. } = e {
                if !self.game.has_store(*region) {
                    continue;
                }
            }
            if let Event::Music { number } = e {
                self.cues.push(*number);
            }
            if let Event::StoreOpened { .. } = e {
                self.screen = store::Screen::default();
            }
            // The square a drop or cursor was asked from is gone.
            if matches!(
                e,
                Event::EnteredRoom { .. } | Event::TookDoor { .. } | Event::EnteredWorldMap { .. }
            ) {
                self.cancel();
            }
            if let Event::TurnStarted { .. } = e {
                self.idle = 0.0;
                self.drained = 0;
                // A drop or cursor belongs to the turn it was asked in: the
                // bar can drain that turn away (movement 2.4) and hand the
                // next key to someone else.
                self.pending_drop = None;
                self.pending_aim = None;
            }
            let kind = match e {
                Event::TurnStarted { .. } | Event::TurnEnded { .. } => Kind::Turn,
                Event::Moved { .. } => Kind::Step,
                Event::Blocked { .. }
                | Event::BumpedCreature { .. }
                | Event::BumpedPlayer { .. }
                | Event::DropRefused { .. }
                | Event::ReadyRefused { .. }
                | Event::CannotFire { .. }
                | Event::RetireRefused { .. }
                | Event::AddRefused => Kind::Block,
                Event::Retired { .. } => Kind::Door,
                Event::PlayerAdded { .. } => Kind::Door,
                Event::PickedUp { .. }
                | Event::GoldPickedUp { .. }
                | Event::Dropped { .. }
                | Event::GoldDropped { .. }
                | Event::LostOnMap { .. }
                | Event::VanishedWhenDropped { .. }
                | Event::Readied { .. }
                | Event::ThingUsedUp { .. }
                | Event::StoreOpened { .. }
                | Event::StoreClosed { .. }
                | Event::Bought { .. }
                | Event::Sold { .. } => Kind::Item,
                Event::StoreRefused { .. } => Kind::Block,
                Event::TookDoor { .. }
                | Event::EnteredRoom { .. }
                | Event::EnteredRegion { .. }
                | Event::LeftRegion { .. }
                | Event::EnteredWorldMap { .. }
                | Event::DoorLeadsNowhere { .. }
                | Event::SentToStart { .. }
                | Event::EnteredArea { .. }
                | Event::LeftArea { .. }
                | Event::AreaClosed { .. } => Kind::Door,
                Event::SpellTriggered { .. }
                | Event::SpellCast { .. }
                | Event::ItemUsed { .. }
                | Event::SpellGone { .. }
                | Event::StatChanged { .. }
                | Event::Given { .. }
                | Event::Music { .. }
                | Event::RoomRidOf { .. }
                | Event::ThingAdded { .. }
                | Event::CreatureSummoned { .. }
                | Event::SummonUnanswered { .. }
                | Event::Encounter { .. }
                | Event::RoomEncounter { .. } => Kind::Spell,
                Event::LongMessage { .. } => Kind::Message { lines: false },
                Event::CastRefused { .. } => Kind::Block,
                Event::Attacked { .. }
                | Event::Fired { .. }
                | Event::Shot { .. }
                | Event::Dodged { .. }
                | Event::MissileHit { .. }
                | Event::MissileStopped { .. }
                | Event::Blow { .. }
                | Event::Broke { .. }
                | Event::CreatureTurned { .. }
                | Event::CreatureRemoved { .. }
                | Event::Died { .. }
                | Event::AllPlayersDead => Kind::Foe,
                Event::CreatureTurn { .. }
                | Event::CreatureMoved { .. }
                | Event::CreatureTookDoor { .. }
                | Event::CreaturePickedUp { .. }
                | Event::CreatureGoldPickedUp { .. }
                | Event::CreatureDropped { .. }
                | Event::CreatureReadied { .. }
                | Event::CreatureMimicked { .. }
                | Event::CreatureUsedUp { .. } => Kind::Creature,
                _ => Kind::Note,
            };
            let mut kind = kind;
            if let Event::LongMessage { text, .. } = e {
                if extended {
                    line = paragraphs(&line);
                } else {
                    // A Classic one's stored lines as paragraphs (client 3).
                    match self.reflow.show(text) {
                        Shown::Paragraphs(p) => line = acs_engine::quoted(&p),
                        Shown::Lines(_) => kind = Kind::Message { lines: true },
                    }
                }
            }
            if matches!(kind, Kind::Message { .. }) && message.is_none() {
                message = Some(self.trimmed + self.log.len());
            }
            let plain = plain(e, &line);
            self.log.push((kind, line, plain));
        }
        if let Some(n) = message {
            self.log_jump = Some(LogJump::Top(n, JUMP_FRAMES));
        } else if matches!(self.log_jump, Some(LogJump::Top(..) | LogJump::Held))
            && self.trimmed + self.log.len() > before
        {
            // Held at a message, and this is what happened next.
            self.log_jump = Some(LogJump::Bottom);
        }
        if self.log.len() > LOG_MAX {
            self.trimmed += self.log.len() - LOG_MAX;
            self.log.drain(..self.log.len() - LOG_MAX);
        }
    }
}

/// A seed that differs between sessions (the engine itself never reads a clock).
pub fn fresh_seed() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
    }
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() * 1000.0) as u64 ^ (js_sys::Math::random() * u32::MAX as f64) as u64
    }
}

/// Parses `n,ne,e,...,wait` (the desktop `--walk` option).
#[cfg(not(target_arch = "wasm32"))]
pub fn parse_commands(s: &str) -> Result<Vec<Command>, String> {
    s.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            let t = t.to_ascii_lowercase();
            let bad =
                || format!("unknown walk step {t:?} (n, ne, ..., wait or rest, idle, drop:T[:dir], gold:N[:dir], ready:T, cast:T[:me|pN|cS|X:Y], use:T[:me|pN|cS|X:Y], fire[:X:Y[:T]], retire[:save|destroy], save, buy:T, sell:T, leave, add[:NAME])");
            let mut parts = t.split(':');
            let head = parts.next().unwrap_or_default();
            let num = |p: Option<&str>| p.and_then(|n| n.parse::<u16>().ok()).ok_or_else(bad);
            let dir = |p: Option<&str>| p.map(|d| parse_dir(d).ok_or_else(bad)).transpose();
            // me, pN (player N) or cS (creature slot S in the player's
            // region); for a cast or use, X:Y is a square instead.
            let target = |p: Option<&str>| -> Result<Option<Who>, String> {
                let Some(p) = p else { return Ok(None) };
                let n = |s: &str| s.parse::<usize>().ok().filter(|&n| n > 0).ok_or_else(bad);
                Ok(Some(match p {
                    "me" => return Ok(None),
                    _ if p.starts_with('p') => Who::Player { player: n(&p[1..])? - 1 },
                    _ if p.starts_with('c') => Who::Creature {
                        region: 0,
                        slot: n(&p[1..])? - 1,
                    },
                    _ => return Err(bad()),
                }))
            };
            Ok(match head {
                "wait" | "rest" => Command::Wait,
                "idle" => Command::Idle,
                "drop" => Command::Drop {
                    thing: num(parts.next())?,
                    dir: dir(parts.next())?,
                },
                "gold" => Command::DropGold {
                    amount: num(parts.next())?,
                    dir: dir(parts.next())?,
                },
                "ready" => Command::Ready {
                    thing: num(parts.next())?,
                },
                "cast" | "use" => {
                    let thing = num(parts.next())?;
                    let rest: Vec<&str> = parts.by_ref().collect();
                    let (at, target) = match rest.as_slice() {
                        [x, y] => {
                            let n = |v: &str| v.parse::<u8>().map_err(|_| bad());
                            (Some((n(x)?, n(y)?)), None)
                        }
                        [] => (None, None),
                        [w] => (None, target(Some(w))?),
                        _ => return Err(bad()),
                    };
                    if head == "cast" {
                        Command::Cast { thing, at, target }
                    } else {
                        Command::Use { thing, at, target }
                    }
                }
                "buy" => Command::Buy {
                    thing: num(parts.next())?,
                },
                "sell" => Command::Sell {
                    thing: num(parts.next())?,
                },
                "leave" => Command::LeaveStore,
                "save" => Command::SaveGame,
                "fire" => {
                    let target = match parts.next() {
                        None => None,
                        Some(x) => {
                            let x = num(Some(x))?;
                            let y = num(parts.next())?;
                            Some((
                                u8::try_from(x).map_err(|_| bad())?,
                                u8::try_from(y).map_err(|_| bad())?,
                            ))
                        }
                    };
                    let weapon = parts.next().map(|w| num(Some(w))).transpose()?;
                    Command::Fire { target, weapon }
                }
                "retire" => Command::Retire {
                    save: match parts.next() {
                        None | Some("save") => true,
                        Some("destroy") => false,
                        Some(_) => return Err(bad()),
                    },
                },
                "add" => Command::CreatePlayer {
                    name: parts.next().unwrap_or("someone").to_ascii_uppercase(),
                    picture: None,
                },
                d => Command::Move {
                    dir: parse_dir(d).ok_or_else(bad)?,
                },
            })
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_dir(s: &str) -> Option<Dir> {
    Some(match s {
        "n" => Dir::N,
        "ne" => Dir::NE,
        "e" => Dir::E,
        "se" => Dir::SE,
        "s" => Dir::S,
        "sw" => Dir::SW,
        "w" => Dir::W,
        "nw" => Dir::NW,
        _ => return None,
    })
}

/// A held direction key repeats after this (s), then every `KEY_REPEAT`,
/// as a gamepad's does (client 4), whatever the system's key repeat.
const KEY_DELAY: f64 = 0.35;
const KEY_REPEAT: f64 = 0.18;

/// The direction keys held down, each with when its next repeat is due.
#[derive(Debug, Default, Clone)]
struct KeyRepeat {
    held: Vec<(Key, f64)>,
}

impl KeyRepeat {
    /// Whether a press of `key` at `now` (a system repeat when `repeat`)
    /// steps: a new press always, a repeat once its time has come.
    fn step(&mut self, key: Key, repeat: bool, now: f64) -> bool {
        let i = self.held.iter().position(|&(k, _)| k == key);
        match (repeat, i) {
            (true, Some(i)) if now >= self.held[i].1 => {
                self.held[i].1 = now + KEY_REPEAT;
                true
            }
            (true, Some(_)) => false,
            // A repeat whose first press this view didn't see (it went
            // to a text field, or came before play): its clock starts.
            (true, None) => {
                self.held.push((key, now + KEY_DELAY));
                false
            }
            (false, _) => {
                self.held.retain(|&(k, _)| k != key);
                self.held.push((key, now + KEY_DELAY));
                true
            }
        }
    }

    fn release(&mut self, key: Key) {
        self.held.retain(|&(k, _)| k != key);
    }
}

fn key_commands(ctx: &egui::Context, keys: &mut KeyRepeat) -> Vec<Command> {
    const KEYS: [(Key, Option<Dir>); 23] = [
        (Key::ArrowUp, Some(Dir::N)),
        (Key::ArrowDown, Some(Dir::S)),
        (Key::ArrowLeft, Some(Dir::W)),
        (Key::ArrowRight, Some(Dir::E)),
        (Key::W, Some(Dir::N)),
        (Key::S, Some(Dir::S)),
        (Key::A, Some(Dir::W)),
        (Key::D, Some(Dir::E)),
        (Key::Q, Some(Dir::NW)),
        (Key::E, Some(Dir::NE)),
        (Key::Z, Some(Dir::SW)),
        (Key::C, Some(Dir::SE)),
        (Key::Home, Some(Dir::NW)),
        (Key::PageUp, Some(Dir::NE)),
        (Key::End, Some(Dir::SW)),
        (Key::PageDown, Some(Dir::SE)),
        (Key::Num8, Some(Dir::N)),
        (Key::Num2, Some(Dir::S)),
        (Key::Num4, Some(Dir::W)),
        (Key::Num6, Some(Dir::E)),
        (Key::Space, None),
        (Key::Enter, None),
        (Key::Num5, None),
    ];
    const DIAGONAL_DIGITS: [(Key, Dir); 4] = [
        (Key::Num7, Dir::NW),
        (Key::Num9, Dir::NE),
        (Key::Num1, Dir::SW),
        (Key::Num3, Dir::SE),
    ];
    // Text fields keep their keys.
    if ctx.memory(|m| m.focused().is_some()) {
        return Vec::new();
    }
    let command = |key: Key| {
        KEYS.iter()
            .find(|&&(k, _)| k == key)
            .map(|&(_, d)| d.map_or(Command::Wait, |dir| Command::Move { dir }))
            .or_else(|| {
                DIAGONAL_DIGITS
                    .iter()
                    .find(|&&(k, _)| k == key)
                    .map(|&(_, dir)| Command::Move { dir })
            })
    };
    // A menu open (Fire, Retire, Cast): Space and Enter are its, not Rest.
    let menu = egui::Popup::is_any_open(ctx);
    // Every press in the frame, in order: on a slow frame two quick
    // presses arrive together, and both are steps. A held key's system
    // repeats: none for Rest (a held Space would rest turn after turn),
    // and a direction at the gamepad's pace.
    ctx.input_mut(|i| {
        let now = i.time;
        let mut out = Vec::new();
        i.events.retain(|e| {
            let egui::Event::Key {
                key,
                pressed,
                repeat,
                modifiers,
                ..
            } = e
            else {
                return true;
            };
            if !pressed {
                keys.release(*key);
                return true;
            }
            if !modifiers.matches_logically(Modifiers::NONE) {
                return true;
            }
            let Some(cmd) = command(*key) else {
                return true;
            };
            if cmd == Command::Wait {
                if menu {
                    return true;
                }
                if !repeat {
                    out.push(cmd);
                }
            } else if keys.step(*key, *repeat, now) {
                out.push(cmd);
            }
            false
        });
        out
    })
}

pub fn show(doc: &mut Doc, ui: &mut egui::Ui) {
    // Play opens with the title and the intro (client 3.3).
    if doc.opening.is_some() {
        super::opening::show(doc, ui);
        return;
    }
    // A new game begins with its character (client 4.2).
    if doc.walk.is_none() {
        show_new_character(doc, ui);
        return;
    }
    {
        let walk = doc.walk.as_mut().unwrap();
        walk.simple_shops = crate::access::Access::get(ui.ctx()).simple_shops;
        // Escape leaves a store, its screen or its list (client 4.1).
        if walk.game.store_visit().is_some()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            if walk.screen_open() {
                walk.store_ask(store::Ask::Leave);
            } else {
                walk.apply(Command::LeaveStore);
            }
        }
        if walk.waiting()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            walk.cancel();
        }
        // The pad follows the last input: a touch shows it, a key hides
        // it (client 4).
        let (touched, keyed) = ui.ctx().input(|i| {
            let any = |f: fn(&egui::Event) -> bool| i.events.iter().any(f);
            (
                any(|e| matches!(e, egui::Event::Touch { .. })),
                any(|e| matches!(e, egui::Event::Key { pressed: true, .. })),
            )
        });
        if touched {
            walk.touch = true;
        } else if keyed {
            walk.touch = false;
        }
        // Sound may start once the player has done something (client 6).
        if touched || keyed || ui.ctx().input(|i| i.pointer.any_pressed()) {
            doc.audio.unlock();
        }
        for cmd in key_commands(ui.ctx(), &mut walk.keys) {
            walk.key(cmd);
        }
        // The original's bar drains while the player does nothing
        // (movement 2.4); the clock stops in a store, while typing, out of
        // focus, and in turn-based play.
        let ctx = ui.ctx();
        let paused = doc.turn_based
            || walk.game.is_over()
            || walk.game.won().is_some()
            || walk.game.store_visit().is_some()
            || ctx.memory(|m| m.focused().is_some())
            || !ctx.input(|i| i.focused);
        if !paused {
            let dt = f64::from(ctx.input(|i| i.stable_dt));
            let wait = walk.drain(dt);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait.min(0.1)));
        }
    }
    let mut click: Option<Command> = None;
    let mut other: Option<SavedCharacter> = None;
    let mut fire: Option<(Option<u16>, bool)> = None;
    let mut restart: Option<Rules> = None;
    // Restart asked for, and the answer to the question it brings.
    let mut ask: Option<Rules> = None;
    let mut keep_playing = false;
    let mut resume = false;
    let mut save_game = false;
    let mut aim: Option<Aim> = None;
    let mut load_game = false;
    let walk = doc.walk.as_mut().unwrap();

    let mut show_info = doc.show_info;
    egui::Panel::right("walk-info")
        .resizable(true)
        .default_size(340.0)
        .size_range(panel_width(ui))
        .show_collapsible(ui, &mut show_info, |ui| {
            // Taller than the window on a short screen: it scrolls
            // (client 2).
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // The store screen takes only its own keys and buttons (client
            // 4.1): the menu's actions and the inventory's wait.
            let shop = walk.screen_open();
            let g = &walk.game;
            let p = g.current_player();
            // Nobody in play: the engine has cleared every record (magic
            // 7.4), so there is no one to show, only the ways back in.
            let over = g.is_over();
            if over {
                ui.heading("Nobody in play");
            } else {
                let heading = if g.players().len() > 1 {
                    format!("{}'s turn", p.name)
                } else {
                    p.name.clone()
                };
                ui.heading(RichText::new(heading).color(player_colour(ui.ctx(), g.current())));
                ui.label(place_name(g, p.at));
            }
            // Winning 4.3: play is over; only a new game or the end screen.
            let won = g.won().is_some();
            if won {
                ui.label(RichText::new("The adventure is won.").color(Color32::from_rgb(255, 215, 0)));
                if walk.ending_closed && ui.button("Show the ending").clicked() {
                    walk.ending_closed = false;
                }
            }
            if over || !p.alive {
                ui.label(
                    RichText::new("Nobody in play. Resume from the last save, or add someone.")
                        .color(Color32::from_rgb(255, 110, 110)),
                );
            }
            if !won
                && !g.log().is_empty()
                && ui
                .button("Resume from last save")
                .on_hover_text(
                    "The original saves when a visit to another region begins, and at the end of a round in which SAVE GAME was chosen or a player retired with Save.",
                )
                .clicked()
            {
                // After a death it is the way back; with someone playing
                // it throws away what was played since, so it asks first.
                if !over && p.alive {
                    walk.confirm_resume = true;
                } else {
                    resume = true;
                }
            }
            if walk.confirm_resume && !won && !over && p.alive {
                ui.group(|ui| {
                    ui.label(
                        RichText::new("Go back to the last save? What has been played since is lost.")
                            .color(Color32::from_rgb(255, 215, 0)),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Resume").clicked() {
                            resume = true;
                        }
                        if ui.button("Keep playing").clicked() {
                            walk.confirm_resume = false;
                        }
                    });
                });
            }
            let hindered = !over && g.is_hindered(g.current());
            let slowed = match (p.turn_moves < p.speed, hindered) {
                (true, true) => format!(" (slowed from {}, hindered)", p.speed),
                (true, false) => format!(" (slowed from {})", p.speed),
                _ => String::new(),
            };
            let drained = if doc.turn_based || p.moves_left == 0 {
                0.0
            } else {
                walk.drain_part() as f32
            };
            if !over && !won {
                bar(
                    ui,
                    (p.moves_left as f32 - drained) / p.turn_moves.max(1) as f32,
                    None,
                    format!("moves {} of {}{slowed}", p.moves_left, p.turn_moves),
                );
            }
            if !won {
                party_panel(
                    ui,
                    &doc.tiles,
                    g,
                    &walk.roster.gone,
                    (&mut walk.new_name, &mut walk.new_picture),
                    &mut click,
                );
            }
            if !over && !won {
                ui.add_enabled_ui(!shop, |ui| {
                    actions_panel(ui, g, walk.pending_aim.is_some(), &mut fire, &mut click);
                });
                roster_panel(ui, g, &walk.roster, &mut click);
                others_panel(ui, g, walk.fingerprint(), &walk.others, walk.pending_other.as_ref(), &mut other);
                ui.separator();
                stats_panel(ui, g);
                ui.add_enabled_ui(!shop, |ui| {
                    inventory_panel(
                        ui,
                        g,
                        &mut walk.pending_drop,
                        &mut walk.gold_amount,
                        (&mut aim, doc.details),
                        &mut click,
                    );
                });
                creatures_panel(ui, g, doc.details);
            } else if !won {
                // After a win the engine takes no more commands, so no
                // one joins (client 3.2).
                roster_panel(ui, g, &walk.roster, &mut click);
                others_panel(ui, g, walk.fingerprint(), &walk.others, walk.pending_other.as_ref(), &mut other);
                ui.separator();
            }
            // Settings and save files, out of the way until wanted; open
            // while a restart waits for its answer.
            ui.add_space(4.0);
            egui::CollapsingHeader::new("Game options")
                .id_salt("walk-game-options")
                .open(walk.confirm.is_some().then_some(true))
                .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut rules = g.rules();
                if ui
                    .checkbox(&mut rules.diagonals, "Diagonal moves")
                    .on_hover_text(
                        "Off in the original (measured on the C64); changing it restarts the walk.",
                    )
                    .changed()
                {
                    ask = Some(rules);
                }
                let mut pad = doc.pad.unwrap_or(walk.touch);
                if ui
                    .checkbox(&mut pad, "On-screen pad")
                    .on_hover_text("Arrows and Rest on the board; shows by itself after a touch.")
                    .changed()
                {
                    doc.pad = Some(pad);
                }
                ui.checkbox(&mut doc.turn_based, "Turn-based").on_hover_text(
                    "The bar waits for you. Off: it drains while you do nothing, a step about every 7 seconds, as in the original.",
                );
                ui.checkbox(&mut doc.details, "Show more details").on_hover_text(
                    "What a designer sees: creatures' ratings and whether they are friend or foe, \
                     the chance of each blow and spell, and how spells work. \
                     Off, you know only what a player of the original would.",
                );
                if ui.button("Restart").clicked() {
                    ask = Some(g.rules());
                }
            });
            // A new game ends this one, kept game and all: asked first.
            if let Some(rules) = walk.confirm {
                ui.group(|ui| {
                    let what = if rules.diagonals != g.rules().diagonals {
                        "Changing diagonal moves starts a new game."
                    } else {
                        "Start a new game?"
                    };
                    ui.label(
                        RichText::new(format!("{what} This one ends; Save to file first to keep it."))
                            .color(Color32::from_rgb(255, 215, 0)),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("New game").clicked() {
                            restart = Some(rules);
                        }
                        if ui.button("Keep playing").clicked() {
                            keep_playing = true;
                        }
                    });
                });
            }
            ui.horizontal_wrapped(|ui| {
                let audio = &mut doc.audio;
                let mut changed = ui
                    .checkbox(&mut audio.on, "Sound")
                    .on_hover_text("Play Music's cues (client 6).")
                    .changed();
                let mut pct = (audio.volume * 100.0).round();
                // A slider and its value are one widget a wrapping row can't
                // break, so neither may be wider than the column: wider, it
                // would push the column's edge under the board (client 2).
                let width = ui.spacing().slider_width.min(ui.max_rect().width());
                ui.spacing_mut().slider_width = width;
                changed |= ui
                    .add_enabled(
                        audio.on,
                        egui::Slider::new(&mut pct, 0.0..=100.0).show_value(false),
                    )
                    .changed();
                ui.label(format!("{pct}%"));
                audio.volume = pct / 100.0;
                if changed {
                    audio.apply_controls();
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Save to file…")
                    .on_hover_text(
                        "Writes the seed and the commands played (docs/saves.md); \
                         load it over the same adventure.",
                    )
                    .clicked()
                {
                    save_game = true;
                }
                if ui
                    .button("Load from file…")
                    .on_hover_text("Opens a save file; dropping one on the window works too.")
                    .clicked()
                {
                    load_game = true;
                }
            });
            ui.label(RichText::new(format!("seed {} · {}", g.seed(), commands(g.log().len()))).weak());
                });
            });
        });

    // The on-screen pad: its own strip at the bottom, under the thumbs,
    // never over the board (client 4).
    let mut pad_key = None;
    if doc.pad.unwrap_or(walk.touch) {
        let fire = !walk.waiting() && walk.fire_ready();
        let waiting = walk.waiting();
        // Diagonal arrows only where diagonal steps are on, or with a
        // cursor up, which moves diagonally either way (client 4).
        let diagonals = walk.diagonals_allowed();
        egui::Panel::bottom("walk-pad").show(ui, |ui| {
            pad_key = touch_pad(ui, waiting, fire, diagonals);
        });
    }

    // The message log: always shown in play mode, whatever else is hidden
    // (client 2, 3).
    let height = ui.ctx().content_rect().height();
    let narrow = ui.ctx().content_rect().width() < crate::app::NARROW;
    // Whether a message's top reached the log's top this frame.
    let mut landed = false;
    // The board is 15 x 10 squares (3:2): on a tall window the log also
    // takes the height the board can't use.
    let left = ui.available_rect_before_wrap();
    let spare = left.height() - left.width() * 2.0 / 3.0 - 8.0;
    let share = height * if narrow { 0.22 } else { 0.30 };
    egui::Panel::bottom("walk-log")
        .resizable(true)
        .default_size(share.max(spare).min(height * 0.6))
        .size_range(48.0..=height * 0.6)
        .show(ui, |ui| {
            // Both ways: a long message laid out as a picture keeps its lines.
            // Held to the panel: content taller than it would otherwise
            // grow the panel to its largest size.
            // Ordinary lines wrap to what is in view, not to the widest
            // long message, which would run them past the panel's edge.
            let visible = ui.available_width();
            // The filter by kind (client 3): long messages always show.
            let hidden = walk.log_hidden.iter().filter(|&&h| h).count();
            let label = if hidden == 0 {
                "Filter".to_string()
            } else {
                format!("Filter ({hidden} hidden)")
            };
            ui.menu_button(RichText::new(label).small(), |ui| {
                for (g, name) in LOG_GROUPS.iter().enumerate() {
                    let mut on = !walk.log_hidden[g];
                    if ui.checkbox(&mut on, *name).changed() {
                        walk.log_hidden[g] = !on;
                    }
                }
            });
            // Not stuck to the bottom while a message is held at its top:
            // sticking would pull a message taller than the log back down
            // to its end, its first lines out of view.
            let held = matches!(walk.log_jump, Some(LogJump::Top(..) | LogJump::Held));
            egui::ScrollArea::both()
                .max_height(ui.available_height())
                .stick_to_bottom(!held)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let access = crate::access::Access::get(ui.ctx());
                    // The kit font at 2x (client 7.1).
                    let font = crate::fonts::kit(ui.ctx(), 22.0, false);
                    // Long messages wrap as paragraphs (client 3); only a
                    // Classic one laid out as a picture keeps its lines.
                    let jump = walk.log_jump;
                    // The last line shown, not the last kept: a hidden
                    // last line (details off, a filtered group) would
                    // leave the jump to the bottom with nothing to aim at.
                    let shown = |kind: &Kind, line: &String, plain: &Plain| {
                        !kind.group().is_some_and(|g| walk.log_hidden[g])
                            && plain.shown(line, doc.details).is_some()
                    };
                    let last = walk.log.iter().rposition(|(k, l, p)| shown(k, l, p));
                    for (i, (kind, line, plain)) in walk.log.iter().enumerate() {
                        if !shown(kind, line, plain) {
                            continue;
                        }
                        let Some(line) = plain.shown(line, doc.details) else {
                            continue;
                        };
                        // A symbol as well as a colour (client 7).
                        let t = match kind_mark(*kind, &access) {
                            Some((sym, colour)) => RichText::new(format!("{sym} {line}")).color(colour),
                            None => RichText::new(line),
                        };
                        let t = match kind {
                            Kind::Turn | Kind::Step => t.weak(),
                            // Not italics: a slanted pixel font blurs.
                            Kind::Message { .. } => t.color(Color32::from_rgb(251, 241, 207)),
                            _ => t,
                        };
                        let t = t.font(font.clone());
                        let rect = if *kind == (Kind::Message { lines: true }) {
                            ui.add(egui::Label::new(t).extend()).rect
                        } else {
                            ui.allocate_ui(egui::vec2(visible, 0.0), |ui| ui.label(t))
                                .response
                                .rect
                        };
                        let align = match jump {
                            Some(LogJump::Top(n, _)) if n == walk.trimmed + i => Some(egui::Align::TOP),
                            Some(LogJump::Bottom) if Some(i) == last => Some(egui::Align::BOTTOM),
                            _ => None,
                        };
                        if align == Some(egui::Align::TOP) {
                            landed = (rect.top() - ui.clip_rect().top()).abs() < 1.0;
                        }
                        if let Some(align) = align {
                            ui.scroll_to_rect_animation(
                                rect,
                                Some(align),
                                egui::style::ScrollAnimation::none(),
                            );
                        }
                    }
                });
        });
    // A message's top: until it is at the log's top (the panels and the
    // wrap can take several frames to settle), for at most JUMP_FRAMES
    // (it can't reach the top when little follows it); then held, so the
    // log can be scrolled by hand. The bottom: once.
    walk.log_jump = match walk.log_jump {
        Some(LogJump::Top(n, k)) if !landed && k > 1 => {
            ui.ctx().request_repaint();
            Some(LogJump::Top(n, k - 1))
        }
        Some(LogJump::Top(..) | LogJump::Held) => Some(LogJump::Held),
        _ => None,
    };

    let screen = walk.screen_open();
    let mut store_ask = None;
    if screen {
        egui::Panel::bottom("store-line").show(ui, |ui| store::prompt_bar(ui, walk, &mut store_ask));
    } else if walk.game.store_visit().is_some() {
        store_window(ui.ctx(), &walk.game, &mut click);
    }
    // Winning 4.6: the end screen, until put aside to look at the board.
    if walk.game.won().is_some() && !std::mem::replace(&mut walk.win_counted, true) {
        crate::count::event("won");
    }
    if walk.game.won().is_some() && !walk.ending_closed {
        ending_window(
            ui.ctx(),
            &walk.game,
            &doc.credits,
            &mut restart,
            &mut walk.ending_closed,
        );
    }

    let board = egui::CentralPanel::no_frame().show(ui, |ui| {
        if screen {
            if let Some((x, y)) = store::draw_store(&doc.tiles, ui, walk) {
                store_ask = Some(store::Ask::Square(x, y));
            }
            return None;
        }
        let g = &walk.game;
        let at = g.current_player().at;
        match at {
            Location::World { x, y } => draw_map(&doc.tiles, ui, g, x, y),
            Location::Room { region, room, .. } => {
                let cursor = walk.pending_aim.map(|(_, xy)| xy);
                draw_room(&doc.tiles, ui, g, (region, room), cursor, doc.details)
            }
        }
    });
    // Clicks and taps on the board (client 4); the cursor follows the
    // pointer only while it moves, so the keys can still move it.
    match board.inner {
        Some((at, true)) => walk.click(at),
        Some((at, false)) if ui.ctx().input(|i| i.pointer.delta() != egui::Vec2::ZERO) => walk.hover(at),
        _ => {}
    }

    if let Some(a) = store_ask {
        walk.store_ask(a);
    }
    if let Some(cmd) = click {
        walk.apply(cmd);
    }
    if let Some(c) = other {
        walk.add_other(c);
    }
    if let Some((weapon, aim)) = fire {
        walk.start_fire(weapon, aim);
    }
    if let Some(a) = aim {
        walk.start_aim(a);
    }
    // A gamepad's Fire is the pad's (client 4).
    if ui
        .ctx()
        .data_mut(|d| d.remove_temp::<bool>(crate::gamepad::fire_id()))
        .is_some()
        && pad_key.is_none()
        && !walk.waiting()
        && walk.fire_ready()
    {
        pad_key = Some(PadKey::Fire);
    }
    match pad_key {
        Some(PadKey::Key(cmd)) => walk.key(cmd),
        Some(PadKey::Cancel) => walk.cancel(),
        Some(PadKey::Fire) => walk.start_fire(None, true),
        None => {}
    }
    if resume {
        walk.resume();
    }
    if save_game {
        let (name, text) = walk.save_file(&doc.decoded.adventure);
        crate::savefile::offer(name, text);
    }
    if load_game {
        doc.pick = true;
    }
    // Play Music (client 6): what this frame's commands played.
    for n in walk.take_cues() {
        doc.audio.play(n);
    }
    // New log lines for a screen reader (client 7).
    crate::live::announce(&walk.take_unannounced(doc.details));
    if keep_playing {
        walk.confirm = None;
    }
    if let Some(rules) = ask {
        // Nothing played yet: nothing to lose, no question.
        if walk.game.log().is_empty() {
            restart = Some(rules);
        } else {
            walk.confirm = Some(rules);
        }
    }
    if let Some(rules) = restart {
        // A new game: a new character first (client 4.2).
        doc.walk = None;
        doc.creating = Some(NewCharacter::new(&doc.decoded.adventure, rules));
        doc.opening = Some(super::opening::Opening::Title);
    }
}

/// The height the scrolled part of a window centred on the screen may
/// take: the screen less the window's title bar, frame and margins, and
/// `rows` rows of buttons kept under the scrolled part (client 2: no
/// button off the screen at any size or text size).
fn window_scroll_height(ui: &egui::Ui, rows: usize) -> f32 {
    let s = ui.spacing();
    let screen = ui.ctx().content_rect().height();
    let title = ui.text_style_height(&egui::TextStyle::Heading) + 2.0 * s.item_spacing.y + 8.0;
    let button = s
        .interact_size
        .y
        .max(ui.text_style_height(&egui::TextStyle::Button) + 2.0 * s.button_padding.y)
        + s.item_spacing.y;
    // The frame and margins round the window, and the gap kept to the
    // screen's edges, top and bottom.
    let frame = s.window_margin.sum().y + 32.0;
    (screen - title - rows as f32 * button - 8.0 - frame).max(48.0)
}

/// The end screen (winning 4.6): the ending's long message as paragraphs,
/// who won, the bundle's credits, and a new game or a last look around.
fn ending_window(
    ctx: &egui::Context,
    g: &Game,
    credits: &[String],
    restart: &mut Option<Rules>,
    closed: &mut bool,
) {
    let Some(w) = g.won() else { return };
    let adv = g.adventure();
    let text = adv
        .endings
        .get(w.ending)
        .and_then(|e| adv.long_messages.get(usize::from(e.message).wrapping_sub(1)))
        .map(|t| paragraphs(t))
        .unwrap_or_default();
    let who = g.players().get(w.player).map_or("", |p| p.name.trim());
    let font = crate::fonts::kit(ctx, 22.0, false);
    egui::Window::new(RichText::new("The end").strong())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .max_width((ctx.content_rect().width() - 32.0).clamp(200.0, 560.0))
        .show(ctx, |ui| {
            // The text scrolls, the buttons stay in view (client 2).
            egui::ScrollArea::vertical()
                .max_height(window_scroll_height(ui, 1))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(adv.name.trim())
                            .font(font.clone())
                            .color(Color32::from_rgb(255, 215, 0)),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(text)
                            .font(font)
                            .color(Color32::from_rgb(251, 241, 207)),
                    );
                    ui.add_space(6.0);
                    if !who.is_empty() {
                        ui.label(format!("Won by {who}."));
                    }
                    if !credits.is_empty() {
                        ui.add_space(4.0);
                        for c in credits {
                            ui.label(RichText::new(c).weak());
                        }
                    }
                });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("New game").clicked() {
                    *restart = Some(g.rules());
                }
                if ui
                    .button("Look around")
                    .on_hover_text("Close this and see the board as it ended; play is over.")
                    .clicked()
                {
                    *closed = true;
                }
            });
        });
}

/// The open store as a list (Options > Simplify shops; the store screen,
/// store.rs, is the default): its stock with the buying prices, the
/// player's goods with the store's offers, and the way out.
fn store_window(ctx: &egui::Context, g: &Game, click: &mut Option<Command>) {
    let Some(offers) = g.store_offers() else { return };
    let a = g.adventure();
    let p = &g.players()[offers.player];
    let name = |t: u16| {
        a.things
            .get((t as usize).wrapping_sub(1))
            .map(|t| t.name.trim().to_string())
            .unwrap_or_else(|| format!("thing {t}"))
    };
    egui::Window::new("Store")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .max_width((ctx.content_rect().width() - 32.0).max(200.0))
        .show(ctx, |ui| {
            ui.label(format!("{} has {} gold to spend.", p.name, offers.gold));
            ui.separator();
            // The lists scroll, the way out stays in view (client 2); the
            // gold line and separators count as a row each.
            egui::ScrollArea::vertical()
                .max_height(window_scroll_height(ui, 3))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(RichText::new("For sale").strong());
                    if offers.buy.is_empty() {
                        ui.label(RichText::new("Nothing in stock.").weak());
                    }
                    for o in &offers.buy {
                        ui.horizontal(|ui| {
                            let count = if o.count > 1 {
                                format!("{} x ", o.count)
                            } else {
                                String::new()
                            };
                            ui.label(format!("{count}{}: {} gold", name(o.thing), o.price));
                            let button =
                                ui.add_enabled(o.refusal.is_none(), egui::Button::new("Buy").small());
                            let button = if o.kept {
                                button
                            } else {
                                button.on_hover_text("You carry as many as you can: this one would be lost.")
                            };
                            if button.clicked() {
                                *click = Some(Command::Buy { thing: o.thing });
                            }
                        });
                    }
                    ui.separator();
                    ui.label(RichText::new("To sell").strong());
                    if offers.sell.is_empty() {
                        ui.label(RichText::new("Nothing the store would buy.").weak());
                    }
                    for o in &offers.sell {
                        ui.horizontal(|ui| {
                            ui.label(format!("{}: the store offers {}", name(o.thing), o.offer));
                            if ui.small_button("Sell").clicked() {
                                *click = Some(Command::Sell { thing: o.thing });
                            }
                        });
                    }
                });
            ui.separator();
            if ui.button("Leave the store").clicked() {
                *click = Some(Command::LeaveStore);
            }
        });
}

/// What the on-screen pad asked for.
enum PadKey {
    /// A key, as the keyboard's: a step or Wait.
    Key(Command),
    Cancel,
    Fire,
}

/// The on-screen pad (client 4): eight arrows round Rest on the left,
/// and on the right Cancel while a drop or cursor waits and Fire when it
/// needs no menu. Without `diagonals` the corner keys are left empty.
fn touch_pad(ui: &mut egui::Ui, waiting: bool, fire: bool, diagonals: bool) -> Option<PadKey> {
    const KEY: f32 = 52.0;
    const GAP: f32 = 4.0;
    let mut out = None;
    ui.add_space(GAP);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
        ui.vertical(|ui| {
            use Dir::*;
            for row in [
                [Some(NW), Some(N), Some(NE)],
                [Some(W), None, Some(E)],
                [Some(SW), Some(S), Some(SE)],
            ] {
                ui.horizontal(|ui| {
                    for d in row {
                        let corner = d.is_some_and(|d| {
                            let (dx, dy) = d.delta();
                            dx != 0 && dy != 0
                        });
                        if corner && !diagonals {
                            ui.allocate_exact_size(egui::vec2(KEY, KEY), egui::Sense::hover());
                            continue;
                        }
                        if pad_key(ui, KEY, d, if waiting { "OK" } else { "Rest" }) {
                            out = Some(PadKey::Key(d.map_or(Command::Wait, |dir| Command::Move { dir })));
                        }
                    }
                });
            }
        });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
            let mut big = |ui: &mut egui::Ui, label: &str, key: PadKey| {
                let b = egui::Button::new(RichText::new(label).size(16.0)).min_size(egui::vec2(104.0, KEY));
                if ui.add(b).clicked() {
                    out = Some(key);
                }
            };
            if fire {
                big(ui, "Fire", PadKey::Fire);
            }
            if waiting {
                big(ui, "Cancel", PadKey::Cancel);
            }
        });
    });
    ui.add_space(GAP);
    out
}

/// One of the pad's square keys: an arrow, or for `None` the centre key
/// (`Wait`), labelled `centre`: Rest (magic 5.6), or OK while a drop or
/// the cursor waits for it.
fn pad_key(ui: &mut egui::Ui, size: f32, dir: Option<Dir>, centre: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let fill = if resp.is_pointer_button_down_on() {
        ui.visuals().selection.bg_fill
    } else {
        Color32::from_black_alpha(160)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, fill);
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, Color32::from_white_alpha(70)),
        egui::StrokeKind::Inside,
    );
    let ink = Color32::from_white_alpha(230);
    match dir {
        Some(d) => {
            let (dx, dy) = d.delta();
            let v = egui::vec2(dx as f32, dy as f32).normalized() * size * 0.28;
            painter.arrow(rect.center() - v, v * 2.0, Stroke::new(3.0, ink));
        }
        None => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                centre,
                egui::FontId::proportional(14.0),
                ink,
            );
        }
    }
    let label = match dir {
        Some(d) => format!("{d:?}"),
        None => centre.into(),
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    resp.clicked()
}

/// Marker colour of each of the four players (movement 1.4), in the
/// palette chosen (client 7).
fn player_colour(ctx: &egui::Context, player: usize) -> Color32 {
    crate::access::Access::get(ctx).player_colour(player)
}

/// A log kind's symbol and colour (client 7); turns, steps and notes have
/// neither.
fn kind_mark(kind: Kind, a: &crate::access::Access) -> Option<(&'static str, Color32)> {
    use crate::access::okabe::*;
    let pick = |plain: Color32, safe: Color32| if a.colour_blind { safe } else { plain };
    Some(match kind {
        Kind::Block => ("×", pick(Color32::from_rgb(255, 170, 120), ORANGE)),
        Kind::Door => ("»", pick(Color32::from_rgb(120, 220, 255), SKY_BLUE)),
        Kind::Spell => ("*", pick(Color32::from_rgb(230, 160, 255), PURPLE)),
        Kind::Item => ("+", pick(Color32::from_rgb(150, 230, 140), GREEN)),
        Kind::Creature => ("~", pick(Color32::from_rgb(235, 220, 150), YELLOW)),
        Kind::Foe => ("!", pick(Color32::from_rgb(255, 110, 110), VERMILLION)),
        Kind::Message { .. } => ("¶", Color32::from_rgb(255, 240, 200)),
        Kind::Turn | Kind::Step | Kind::Note => return None,
    })
}

/// Everyone playing, whose turn it is, and "Add Someone" (movement 1.4):
/// the new character joins at the start point on the next round.
/// A bar with its caption inside it, or, where the caption would run
/// past the column (large text, a narrow window), on its own wrapped line
/// above the bar (client 2: nothing clips).
fn bar(ui: &mut egui::Ui, fraction: f32, fill: Option<Color32>, caption: String) {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let wide = ui.fonts_mut(|f| f.layout_no_wrap(caption.clone(), font, Color32::WHITE).size().x);
    let fits = wide + 2.0 * ui.spacing().button_padding.x <= ui.available_width();
    let mut b = egui::ProgressBar::new(fraction);
    if let Some(c) = fill {
        b = b.fill(c);
    }
    if fits {
        ui.add(b.text(caption));
    } else {
        ui.label(caption);
        ui.add(b.desired_height(8.0));
    }
}

/// Why the add buttons wait: who joins at the round's end.
fn add_waiting_text(g: &Game) -> String {
    match g.pending_add() {
        Some(n) => format!(
            "{} joins at the end of the round: a round takes one newcomer.",
            n.name().trim()
        ),
        None => String::new(),
    }
}

/// While 4 play, the note the add buttons' hover adds (characters 6.1).
fn full_note(g: &Game) -> &'static str {
    if g.room_for_newcomer() {
        ""
    } else {
        " 4 characters play now: unless one leaves this round, it is refused at its end."
    }
}

fn party_panel(
    ui: &mut egui::Ui,
    tiles: &crate::tiles::Tiles,
    g: &Game,
    gone: &[usize],
    (new_name, new_picture): (&mut String, &mut Option<PictureId>),
    click: &mut Option<Command>,
) {
    let players = g.players();
    if players.len() > 1 && !g.is_over() {
        for (i, p) in players.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 5.0, player_colour(ui.ctx(), i));
                let mut name = RichText::new(&p.name);
                if i == g.current() {
                    name = name.strong();
                }
                if !p.alive {
                    name = name.strikethrough().weak();
                }
                ui.label(name);
                let state = if p.alive {
                    format!("LF {} · {}", p.life_force, place_name(g, p.at))
                } else if gone.contains(&i) {
                    "retired".into()
                } else {
                    "dead".into()
                };
                ui.label(RichText::new(state).weak());
            });
        }
    }
    ui.horizontal_wrapped(|ui| {
        // The newcomer's picture (characters 2.4): a button showing it,
        // opening the grid to choose from.
        let adv = g.adventure();
        let shown = acs_engine::characters::picture_of(adv, *new_picture);
        let side = ui.spacing().interact_size.y;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
        tiles.paint(ui.painter(), scene::floor_picture(adv), rect);
        tiles.paint(ui.painter(), shown, rect);
        ui.painter().rect_stroke(
            rect,
            2.0,
            ui.visuals().widgets.inactive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let resp = resp.on_hover_text("The newcomer's picture: click to choose.");
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_max_width(320.0);
            if newchar::picture_grid(ui, tiles, adv, new_picture, 36.0) {
                ui.close();
            }
        });
        ui.add(
            egui::TextEdit::singleline(new_name)
                .char_limit(acs_engine::NAME_MAX)
                .hint_text(format!("PLAYER {}", players.len() + 1))
                .desired_width(130.0),
        );
        // The engine takes the round's first add and decides at the
        // round's end (characters 6.2, 6.4).
        let waiting = g.pending_add().is_some();
        let full = full_note(g);
        if ui
            .add_enabled(!waiting, egui::Button::new("Add Someone"))
            .on_hover_text(format!(
                "Up to 4 characters play at once; a new one is rolled and joins at the start point at the round's end.{full}"
            ))
            .on_disabled_hover_text(add_waiting_text(g))
            .clicked()
        {
            let typed = new_name.trim().to_uppercase();
            let name = if typed.is_empty() {
                format!("PLAYER {}", players.len() + 1)
            } else {
                typed
            };
            *click = Some(Command::CreatePlayer {
                name,
                picture: *new_picture,
            });
            new_name.clear();
            *new_picture = None;
        }
    });
    if let Some(n) = g.pending_add() {
        ui.label(RichText::new(format!("{} joins at the end of the round.", n.name().trim())).weak());
    }
}

/// The menu's FIRE and RETIRE (combat 8.8, characters 7), and the
/// characters retired with Save. FIRE holding a missile weapon brings the
/// cursor; holding none, the menu of NONE and the missile weapons owned
/// (the engine takes FIRE's move, and the readying's, when it is sent).
fn actions_panel(
    ui: &mut egui::Ui,
    g: &Game,
    aiming: bool,
    fire: &mut Option<(Option<u16>, bool)>,
    click: &mut Option<Command>,
) {
    let a = g.adventure();
    let name = |t: u16| {
        a.things
            .get((t as usize).wrapping_sub(1))
            .map(|t| t.name.trim().to_string())
            .unwrap_or_else(|| format!("thing {t}"))
    };
    if aiming {
        ui.label(
            RichText::new("Aim: arrows or the mouse move the cursor; Space or a click sends it, Esc cancels")
                .color(Color32::from_rgb(255, 215, 0)),
        );
    }
    ui.horizontal_wrapped(|ui| {
        // What FIRE does now, as the engine has it (combat 8.8).
        match g.fire_menu(g.current()) {
            FireMenu::Map | FireMenu::Held => {
                if ui.button("Fire").clicked() {
                    *fire = Some((None, true));
                }
            }
            FireMenu::Choose(owned) => {
                ui.menu_button("Fire", |ui| {
                ui.label(RichText::new("Select a missile weapon").weak());
                if ui.button("NONE").clicked() {
                    *fire = Some((None, false));
                    ui.close();
                }
                for t in owned {
                    if ui.button(name(t)).clicked() {
                        *fire = Some((Some(t), true));
                        ui.close();
                    }
                }
                });
            }
        }
        if ui
            .add_enabled(!aiming, egui::Button::new("Rest"))
            .on_hover_text(
                "The menu's REST: the moves left go at once, each a chance to heal 1 Life Force (up to Constitution), and the turn ends. Space does the same.",
            )
            .clicked()
        {
            *click = Some(Command::Wait);
        }
        if ui
            .button("SAVE GAME")
            .on_hover_text(
                "The menu's SAVE GAME: the game is saved at the end of this round, and a death goes back there. The turn goes on.",
            )
            .clicked()
        {
            *click = Some(Command::SaveGame);
        }
        ui.menu_button("Retire", |ui| {
            ui.label(RichText::new("At the end of the round:").weak());
            if ui.button("Save for later adventures").clicked() {
                *click = Some(Command::Retire { save: true });
                ui.close();
            }
            if ui
                .button("Destroy (never seen again)")
                .on_hover_text("In a room everything carried is left on the square.")
                .clicked()
            {
                *click = Some(Command::Retire { save: false });
                ui.close();
            }
        });
    });
}

/// The characters retired with Save (characters 3.1, 7.3, 7.6): the ones
/// the adventure's disk holds, then this game's. As on the original's
/// add-player screen, each can come back in, joining at the round's end
/// like anyone added (6.2).
fn roster_panel(ui: &mut egui::Ui, g: &Game, roster: &Roster, click: &mut Option<Command>) {
    if roster.saved.is_empty() && roster.disk.is_empty() {
        return;
    }
    // The engine's own waiting add (characters 6.4), whoever asked it.
    let waiting = g.pending_add().is_some();
    let full = full_note(g);
    ui.label(RichText::new("Retired, saved:").weak());
    for p in roster.disk.iter().chain(&roster.saved) {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} · LF {} · {} gold",
                p.name.trim(),
                p.life_force,
                p.gold
            ));
            let b = ui
                .add_enabled(!waiting, egui::Button::new("Rejoin").small())
                .on_hover_text(format!(
                    "Joins at the end of the round as saved: where it retired, with its gear readied (at the start point if that square is taken now).{full}"
                ))
                .on_disabled_hover_text(add_waiting_text(g));
            if b.clicked() {
                *click = Some(Command::Rejoin {
                    player: Box::new(p.clone()),
                });
            }
        });
    }
}

/// Characters retired with Save in other adventures (characters 3.2,
/// 3.3): each joins at the start cell with its ratings, no things, and at
/// least 1,000 gold, taking the picture chosen above.
fn others_panel(
    ui: &mut egui::Ui,
    g: &Game,
    print: &str,
    others: &[SavedCharacter],
    pending: Option<&SavedCharacter>,
    out: &mut Option<SavedCharacter>,
) {
    if others.is_empty() {
        return;
    }
    let open = g.pending_add().is_none() && pending.is_none();
    let full = full_note(g);
    for (own, heading) in [
        (true, "Saved in earlier games:"),
        (false, "From another adventure:"),
    ] {
        let list: Vec<&SavedCharacter> = others.iter().filter(|c| (c.adventure == print) == own).collect();
        if list.is_empty() {
            continue;
        }
        ui.label(RichText::new(heading).weak());
        for c in list {
            other_row(ui, g, c, own, (open, full), out);
        }
    }
}

/// One kept character and its Join button (`others_panel`): one from an
/// earlier game of this adventure as saved (3.1), one from another as 3.3
/// makes it.
fn other_row(
    ui: &mut egui::Ui,
    g: &Game,
    c: &SavedCharacter,
    own: bool,
    (open, full): (bool, &str),
    out: &mut Option<SavedCharacter>,
) {
    ui.horizontal_wrapped(|ui| {
        let p = &c.player;
        if own {
            ui.label(format!("{} · LF {} · {} gold", p.name.trim(), p.life_force, p.gold));
        } else {
            // The gold it joins with, as the engine sets it up (3.3).
            let gold = acs_engine::characters::from_another_adventure(p, None).gold;
            ui.label(format!(
                "{} ({}) · LF {} · {gold} gold",
                p.name.trim(),
                c.adventure_name,
                p.life_force,
            ));
        }
        let what = if own {
            "Joins as saved: where it retired, with its gear readied (at the start point if that square is taken). It leaves the list."
        } else {
            "Joins at the start point with its ratings, Life Force and Power, but none of its things, and at least 1,000 gold. It leaves the list."
        };
        let b = ui
            .add_enabled(open, egui::Button::new("Join").small())
            .on_hover_text(format!("{what}{full}"))
            .on_disabled_hover_text(add_waiting_text(g));
        if b.clicked() {
            *out = Some(c.clone());
        }
    });
}

/// Life Force, Power and the other ratings spells change (magic 3, 5).
fn stats_panel(ui: &mut egui::Ui, g: &Game) {
    use Rating::*;
    // The profile's marks (characters 4): above or below average.
    let p = g.current_player();
    let m = |r: Rating| match p.mark(r) {
        Some(Mark::Up) => "+",
        Some(Mark::Down) => "-",
        None => "",
    };
    let me = Who::Player { player: g.current() };
    let temp = g.temporary_life(me);
    let temp = match temp {
        0 => String::new(),
        t => format!(" ({t:+} wearing off)"),
    };
    bar(
        ui,
        p.life_force as f32 / 63.0,
        Some(Color32::from_rgb(170, 40, 40)),
        format!(
            "Life Force {}{} (Constitution {}{}){temp}",
            p.life_force,
            m(LifeForce),
            p.constitution,
            m(Constitution)
        ),
    );
    bar(
        ui,
        p.power as f32 / 127.0,
        Some(Color32::from_rgb(60, 80, 190)),
        format!(
            "Power {}{} (drifts toward Wisdom {}{})",
            p.power,
            m(Power),
            p.wisdom,
            m(Wisdom)
        ),
    );
    let defense = match p.magic_defense {
        MagicDefense::None => "none",
        MagicDefense::NonMagicHalfDamage => "non-magic half",
        MagicDefense::OnlyMagicDamages => "only magic hurts",
        MagicDefense::MagicHalfDamage => "magic half",
    };
    ui.label(
        RichText::new(format!(
            "Str {}{} · Dex {}{} · Size {}{} · Speed {}{} · Melee {}{} · Missile {}{} · Dodge {}{} · Parry {}{} · Armor skill {}{} · magic defense {defense}",
            p.strength,
            m(Strength),
            p.dexterity,
            m(Dexterity),
            p.size,
            m(Size),
            p.speed,
            m(Speed),
            p.melee,
            m(Melee),
            p.missile,
            m(Missile),
            p.dodge,
            m(Dodge),
            p.parry,
            m(Parry),
            p.armor_skill,
            m(ArmorSkill)
        ))
        .weak(),
    )
    .on_hover_text("+ above average, - below, as the original's profile marks them.");
}

/// "Cast" / "Use" with a menu of targets: the caster and everyone in the
/// room (magic 2.4).
/// The cast or use goes at the square of the one picked (magic 2.4);
/// "yourself" leaves it on the caster's own.
fn target_menu(
    ui: &mut egui::Ui,
    g: &Game,
    label: &str,
    make: impl Fn(Option<(u8, u8)>) -> Command,
    (aim, start, details): (Aim, &mut Option<Aim>, bool),
    click: &mut Option<Command>,
) {
    let me = Who::Player { player: g.current() };
    ui.menu_button(label, |ui| {
        if ui.button("yourself").clicked() {
            *click = Some(make(None));
            ui.close();
        }
        let Location::Room { region, room, .. } = g.current_player().at else {
            return;
        };
        // Client 4: the target cursor, as FIRE's.
        if ui.button("a square…").clicked() {
            *start = Some(aim);
            ui.close();
        }
        for (i, p) in g.players().iter().enumerate() {
            let who = Who::Player { player: i };
            let Location::Room { x, y, .. } = p.at else {
                continue;
            };
            if who != me && p.alive && p.at.room() == Some((region, room)) && ui.button(&p.name).clicked() {
                *click = Some(make(Some((x, y))));
                ui.close();
            }
        }
        for (_, c) in g.residents_in(region, room) {
            let name = if details {
                format!("{} · {},{} · LF {}", c.name.trim(), c.x, c.y, c.life_force)
            } else {
                format!("{} · {},{}", c.name.trim(), c.x, c.y)
            };
            if ui.button(name).clicked() {
                *click = Some(make(Some((c.x, c.y))));
                ui.close();
            }
        }
    });
}

/// Load, gold and the carried things, with Ready and Drop buttons.
fn inventory_panel(
    ui: &mut egui::Ui,
    g: &Game,
    pending: &mut Option<u16>,
    gold_amount: &mut u16,
    (aim, details): (&mut Option<Aim>, bool),
    click: &mut Option<Command>,
) {
    let a = g.adventure();
    let p = g.current_player();
    let (load, cap) = (p.load(a), p.capacity());
    let state = match p.burden(a) {
        acs_engine::inventory::Burden::Stopped => " · overloaded: no moves",
        acs_engine::inventory::Burden::Slowed => " · over half: slowed",
        acs_engine::inventory::Burden::Light => "",
    };
    ui.label(format!("Load {load} of {cap}{state}"));
    let name = |t: u16| {
        a.things
            .get((t as usize).wrapping_sub(1))
            .map(|t| t.name.trim().to_string())
            .unwrap_or_else(|| format!("thing {t}"))
    };
    if let Some(t) = *pending {
        ui.label(
            RichText::new(format!(
                "Drop {}: pick a direction, Space = here, Esc = cancel",
                name(t)
            ))
            .color(Color32::from_rgb(255, 215, 0)),
        );
    }
    if p.gold > 0 {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} {}", p.gold, name(GOLD)));
            ui.add(egui::DragValue::new(gold_amount).range(1..=inventory::PILE_LIMIT.min(p.gold)));
            if ui.small_button("Drop").clicked() {
                *pending = Some(GOLD);
            }
        });
    }
    let mut things = p.possessions.clone();
    things.sort_unstable();
    things.dedup();
    if things.is_empty() && p.gold == 0 {
        ui.label(RichText::new("Carrying nothing.").weak());
    }
    for t in things {
        let kind = a.things.get((t as usize).wrapping_sub(1)).map(|t| &t.kind);
        ui.horizontal_wrapped(|ui| {
            let count = p.count(t);
            let mut label = if count > 1 {
                format!("{count} x {}", name(t))
            } else {
                name(t)
            };
            if p.weapon == Some(t) {
                label.push_str(" (readied)");
            }
            if p.armor == Some(t) {
                label.push_str(" (worn)");
            }
            ui.label(label);
            // Ready and Drop where the engine would take them (inventory
            // 4, 5.2): not a spell, not an owner-only weapon or armor.
            let readiable = g.ready_refusal(g.current(), t).is_none();
            if readiable
                && p.weapon != Some(t)
                && p.armor != Some(t)
                && ui
                    .small_button("Ready")
                    .on_hover_text("Readying armor takes the rest of the turn.")
                    .clicked()
            {
                *click = Some(Command::Ready { thing: t });
            }
            match kind {
                Some(ThingKind::MagicSpell { power, .. }) => {
                    // The chance only with more details (client 3.4).
                    let cost = if details {
                        let chance = g.cast_chance(g.current(), t).unwrap_or(0);
                        format!("cost {power}, {chance}%")
                    } else {
                        format!("cost {power}")
                    };
                    ui.label(RichText::new(cost).weak());
                    target_menu(
                        ui,
                        g,
                        "Cast",
                        |at| Command::Cast {
                            thing: t,
                            at,
                            target: None,
                        },
                        (Aim::Cast(t), &mut *aim, details),
                        click,
                    );
                }
                Some(ThingKind::MagicItem { on_use: true, .. }) => {
                    target_menu(
                        ui,
                        g,
                        "Use",
                        |at| Command::Use {
                            thing: t,
                            at,
                            target: None,
                        },
                        (Aim::Use(t), &mut *aim, details),
                        click,
                    );
                }
                _ => {}
            }
            if g.drop_refusal(g.current(), t).is_none() && ui.small_button("Drop").clicked() {
                *pending = Some(t);
            }
        });
    }
}

/// Colour of a creature's alignment marker.
/// An alignment's mark: its shape in the palette's colour (client 7).
fn alignment_mark(painter: &egui::Painter, c: egui::Pos2, r: f32, a: Alignment) {
    let colour = crate::access::Access::get(painter.ctx()).alignment_colour(a);
    crate::access::alignment_mark(painter, c, r, a, colour);
}

/// "fighter enemy, aggressive, brave" (creatures 4).
fn personality(c: &Creature) -> String {
    let kind = if cr::is_fighter(c) { "fighter" } else { "slinker" };
    let s = c.strategy;
    format!(
        "{kind} {}, {}, {}",
        format!("{:?}", s.alignment).to_lowercase(),
        if s.aggressive { "aggressive" } else { "peaceful" },
        if s.brave { "brave" } else { "cautious" }
    )
}

/// The creatures in the player's room; with `details` (client 3.4), what
/// the AI uses, and their alignment marks.
fn creatures_panel(ui: &mut egui::Ui, g: &Game, details: bool) {
    let Location::Room { region, room, .. } = g.current_player().at else {
        return;
    };
    let a = g.adventure();
    let here: Vec<(usize, &Creature)> = g.residents_in(region, room).collect();
    ui.separator();
    ui.label(RichText::new("Creatures here").strong());
    if here.is_empty() {
        ui.label(RichText::new("None.").weak());
    }
    for (slot, c) in here {
        let name = c.name.trim();
        let random = if g.is_random(region, slot) {
            " (random)"
        } else {
            ""
        };
        if !details {
            ui.label(format!("{name} · {},{}", c.x, c.y));
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
            alignment_mark(ui.painter(), rect.center(), 5.0, c.strategy.alignment);
            ui.label(format!("{name}{random} · {},{}", c.x, c.y));
        });
        let weapon = a
            .things
            .get((c.weapon as usize).wrapping_sub(1))
            .map(|t| format!(" · {}", t.name.trim()))
            .unwrap_or_default();
        let wealth = if c.wealth > 0 {
            format!(" · {} gold", c.wealth)
        } else {
            String::new()
        };
        let wits = match acs_engine::view::wits(c.wisdom) {
            acs_engine::view::Wits::Smart => "smart",
            acs_engine::view::Wits::Dumb => "dumb",
            acs_engine::view::Wits::Sometimes => "sometimes smart",
        };
        let spells = c
            .possessions
            .iter()
            .filter(|p| {
                matches!(
                    a.things.get((p.thing as usize).wrapping_sub(1)).map(|t| &t.kind),
                    Some(ThingKind::MagicSpell { .. })
                )
            })
            .count();
        let spells = match spells {
            0 => String::new(),
            1 => " · 1 spell".into(),
            n => format!(" · {n} spells"),
        };
        let lf = g
            .stat(Who::Creature { region, slot }, Stat::LifeForce)
            .unwrap_or(0);
        ui.label(
            RichText::new(format!(
                "    {} · speed {} · LF {lf}/{} · Power {}/{} ({wits}){spells}{weapon}{wealth}",
                personality(c),
                cr::effective_speed(a, c),
                c.constitution,
                c.power,
                c.wisdom
            ))
            .weak(),
        );
    }
}

fn place_name(g: &Game, at: Location) -> String {
    let a = g.adventure();
    match at {
        Location::World { x, y } => format!("{} · {x},{y}", a.world.name.trim()),
        Location::Room { region: 0, x, y, .. } => {
            format!("{} · encounter · {x},{y}", a.world.name.trim())
        }
        Location::Room { region, room, x, y } => {
            let reg = g.region(region);
            let rname = reg.map(|r| r.name.trim()).unwrap_or("?");
            let room_name = reg
                .and_then(|r| r.rooms.get(room as usize))
                .map(|r| r.name.trim())
                .unwrap_or("?");
            format!("{rname} · {room_name} · {x},{y}")
        }
    }
}

/// A player marker: a ring in the player's colour that stays visible on any
/// picture. With more than one player, the one whose turn it is gets a
/// white outer ring. `nest` shrinks the ring for players sharing a square
/// (0 the outermost).
fn marker(painter: &egui::Painter, rect: Rect, player: usize, current: bool, nest: usize) {
    let r = rect.width().min(rect.height()) * (0.36 - 0.09 * nest.min(3) as f32);
    let c = rect.center();
    if current {
        let outer = r + (r * 0.4).max(2.0);
        painter.circle_stroke(c, outer, Stroke::new((r * 0.35).max(2.0), Color32::BLACK));
        painter.circle_stroke(c, outer, Stroke::new((r * 0.15).max(1.0), Color32::WHITE));
    }
    painter.circle_stroke(c, r, Stroke::new((r * 0.45).max(2.0), Color32::BLACK));
    let colour = player_colour(painter.ctx(), player);
    painter.circle_stroke(c, r, Stroke::new((r * 0.25).max(1.0), colour));
    // The player's number, so colour isn't the only mark (client 7).
    if r >= 5.0 {
        let font = egui::FontId::proportional(r * 1.15);
        let n = (player + 1).to_string();
        painter.text(
            c + egui::vec2(1.0, 1.0),
            egui::Align2::CENTER_CENTER,
            &n,
            font.clone(),
            Color32::BLACK,
        );
        painter.text(c, egui::Align2::CENTER_CENTER, &n, font, colour);
    }
}

/// A player's badge (client 4.2): a disc in the player's colour with its
/// number, in corner `corner` of its square (0 top left, then clockwise).
fn badge(painter: &egui::Painter, rect: Rect, player: usize, corner: usize) {
    let r = (rect.width().min(rect.height()) * 0.17).max(4.0);
    let at = match corner % 4 {
        0 => rect.left_top() + egui::vec2(r, r),
        1 => rect.right_top() + egui::vec2(-r, r),
        2 => rect.right_bottom() + egui::vec2(-r, -r),
        _ => rect.left_bottom() + egui::vec2(r, -r),
    };
    let colour = player_colour(painter.ctx(), player);
    painter.circle_filled(at, r, Color32::from_black_alpha(200));
    painter.circle_stroke(at, r - 0.5, Stroke::new((r * 0.25).max(1.0), colour));
    if r >= 5.0 {
        let font = egui::FontId::proportional(r * 1.3);
        painter.text(
            at,
            egui::Align2::CENTER_CENTER,
            (player + 1).to_string(),
            font,
            colour,
        );
    }
}

/// Draws every living player for which `cell` gives a square in view: its
/// picture (characters 2.4) with its badge, the current player's square
/// outlined when more than one plays (client 4.2). Players sharing a square
/// (all of them at the start, movement 1.2) show the topmost's picture,
/// the current player's if it is there, and every badge. With no picture
/// to show, the ring marker.
fn markers(
    painter: &egui::Painter,
    tiles: &crate::tiles::Tiles,
    g: &Game,
    cell: impl Fn(Location) -> Option<Rect>,
) {
    let many = g.players().len() > 1;
    let mut order = vec![g.current()];
    order.extend((0..g.players().len()).filter(|&i| i != g.current()));
    let mut drawn: Vec<Location> = Vec::new();
    for i in order {
        let p = &g.players()[i];
        let Some(rect) = cell(p.at).filter(|_| p.alive) else {
            continue;
        };
        let nest = drawn.iter().filter(|&&at| at == p.at).count();
        drawn.push(p.at);
        let picture = acs_engine::characters::picture_of(g.adventure(), p.picture);
        match picture.filter(|&pic| tiles.get(pic).is_some()) {
            Some(pic) => {
                if nest == 0 {
                    tiles.paint(painter, Some(pic), rect);
                    if many && i == g.current() {
                        painter.rect_stroke(
                            rect.shrink(1.0),
                            0.0,
                            Stroke::new(3.0, Color32::BLACK),
                            egui::StrokeKind::Inside,
                        );
                        painter.rect_stroke(
                            rect.shrink(1.5),
                            0.0,
                            Stroke::new(1.5, Color32::WHITE),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                if many {
                    badge(painter, rect, i, nest);
                }
            }
            None => marker(painter, rect, i, many && i == g.current(), nest),
        }
    }
}

fn draw_map(
    tiles: &crate::tiles::Tiles,
    ui: &mut egui::Ui,
    g: &Game,
    px: u8,
    py: u8,
) -> Option<(Location, bool)> {
    let map = &g.adventure().world;
    let win = MapWindow::new(map_size(map), map.wraps, (px, py), MAP_VIEW);
    let (cols, rows) = (MAP_VIEW.0 as u32, MAP_VIEW.1 as u32);
    let (resp, painter, grid) = canvas(ui, cols, rows, tiles);
    painter.rect_filled(resp.rect, 0.0, ui.visuals().extreme_bg_color);
    for j in 0..rows {
        for i in 0..cols {
            let Some((mx, my)) = win.square(i as i16, j as i16) else {
                continue;
            };
            let Some(&t) = map.tiles.get(my as usize).and_then(|row| row.get(mx as usize)) else {
                continue;
            };
            let pic = map.terrain.get(t as usize).map(|t| t.picture);
            tiles.paint(&painter, pic, grid.cell_rect(i, j));
        }
    }
    markers(&painter, tiles, g, |at| {
        let Location::World { x, y } = at else { return None };
        win.cell((x, y)).map(|(i, j)| grid.cell_rect(i as u32, j as u32))
    });
    // The square under the pointer, and whether it was clicked (client 4).
    hovered_cell(&resp, &grid).and_then(|(i, j)| {
        let (mx, my) = win.square(i as i16, j as i16)?;
        Some((Location::World { x: mx, y: my }, resp.clicked()))
    })
}

/// The world map's width and height in squares (it need not be square).
fn map_size(map: &acs_core::model::WorldMap) -> (i16, i16) {
    let h = map.tiles.len() as i16;
    let w = map.tiles.first().map_or(0, Vec::len) as i16;
    (w, h)
}

/// Which map square each cell of play mode's map window shows (client 4).
/// A map that wraps is centred on the player and repeats across its edges;
/// one that doesn't stops at its edges, and is centred in the window, with
/// empty cells around it, where it is smaller than the window.
#[derive(Debug, Clone, Copy)]
struct MapWindow {
    size: (i16, i16),
    wraps: bool,
    /// The window's columns and rows.
    view: (i16, i16),
    /// The map square under the window's top-left cell (may lie outside).
    origin: (i16, i16),
}

impl MapWindow {
    fn new(size: (i16, i16), wraps: bool, (px, py): (u8, u8), (cols, rows): (u8, u8)) -> Self {
        let axis = |n: i16, p: u8, view: u8| {
            let (p, view) = (p as i16, view as i16);
            if wraps {
                p - view / 2
            } else if n <= view {
                -((view - n) / 2)
            } else {
                (p - view / 2).clamp(0, n - view)
            }
        };
        let origin = (axis(size.0, px, cols), axis(size.1, py, rows));
        MapWindow {
            size,
            wraps,
            view: (cols as i16, rows as i16),
            origin,
        }
    }

    /// The map square shown in cell `(i, j)`, if any.
    fn square(&self, i: i16, j: i16) -> Option<(u8, u8)> {
        let (w, h) = self.size;
        if w <= 0 || h <= 0 {
            return None;
        }
        let (x, y) = (self.origin.0 + i, self.origin.1 + j);
        if self.wraps {
            Some((x.rem_euclid(w) as u8, y.rem_euclid(h) as u8))
        } else {
            ((0..w).contains(&x) && (0..h).contains(&y)).then_some((x as u8, y as u8))
        }
    }

    /// The window cell that shows map square `(x, y)`, if it is in view
    /// (where the map wraps, the copy nearest the window's top left).
    fn cell(&self, (x, y): (u8, u8)) -> Option<(i16, i16)> {
        let (w, h) = self.size;
        let (mut i, mut j) = (x as i16 - self.origin.0, y as i16 - self.origin.1);
        if self.wraps && w > 0 && h > 0 {
            i = i.rem_euclid(w);
            j = j.rem_euclid(h);
        }
        let (cols, rows) = self.view;
        ((0..cols).contains(&i) && (0..rows).contains(&j)).then_some((i, j))
    }
}

/// The picture a room square shows. An encounter area's door item on top
/// of its square (`door`: the square is an area door) is drawn as an
/// opening on a wall square and as plain floor on an inside one, never as
/// its own picture (encounters 3.5); the opening shows the floor through
/// the wall.
fn square_picture(
    a: &Adventure,
    reg: &acs_core::model::Region,
    r: &acs_core::model::Room,
    sq: &scene::Square,
    door: bool,
) -> Option<acs_core::model::PictureId> {
    let top_is_door = sq.items.first().and_then(|&i| r.items.get(i)).map(|it| it.thing)
        == Some(acs_engine::encounters::AREA_DOOR_THING);
    if !(door && top_is_door && sq.residents.is_empty()) {
        return scene::shown(a, reg, r, sq).1;
    }
    // On a wall square the floor through the opening, inside plain floor.
    scene::floor_picture(a)
}

fn draw_room(
    tiles: &crate::tiles::Tiles,
    ui: &mut egui::Ui,
    g: &Game,
    (region, room): (u8, u8),
    cursor: Option<(u8, u8)>,
    details: bool,
) -> Option<(Location, bool)> {
    let a = g.adventure();
    let reg = g.region(region)?;
    let r = reg.rooms.get(room as usize)?;
    let scene = RoomScene::new(reg, r);
    let door = |x: u8, y: u8| g.area_door(Location::Room { region, room, x, y }).is_some();
    let (resp, painter, grid) = canvas(ui, r.width as u32, r.height as u32, tiles);
    painter.rect_filled(resp.rect, 0.0, ui.visuals().extreme_bg_color);
    for (k, sq) in scene.squares.iter().enumerate() {
        let (x, y) = ((k % r.width as usize) as u32, (k / r.width as usize) as u32);
        let cell = grid.cell_rect(x, y);
        match square_picture(a, reg, r, sq, door(x as u8, y as u8)) {
            // An area door drawn as an opening or floor: that alone.
            Some(pic) if Some(pic) != scene::shown(a, reg, r, sq).1 => tiles.paint(&painter, Some(pic), cell),
            None => tiles.paint(&painter, None, cell),
            Some(_) => {
                for pic in scene::layers(a, reg, r, sq) {
                    tiles.paint(&painter, Some(pic), cell);
                }
            }
        }
    }
    // A mark in the corner of each creature's square shows its alignment,
    // with more details on (client 3.4).
    for c in reg
        .residents
        .iter()
        .filter(|c| details && c.in_use && c.room == room)
    {
        let cell = grid.cell_rect(c.x as u32, c.y as u32);
        let rad = (cell.width().min(cell.height()) * 0.12).max(2.0);
        let at = cell.right_top() + egui::vec2(-rad * 1.4, rad * 1.4);
        alignment_mark(&painter, at, rad, c.strategy.alignment);
    }
    markers(&painter, tiles, g, |at| match at {
        Location::Room {
            region: rg,
            room: rm,
            x,
            y,
        } if (rg, rm) == (region, room) => Some(grid.cell_rect(x as u32, y as u32)),
        _ => None,
    });
    // FIRE's target cursor (combat 8.8.3).
    if let Some((x, y)) = cursor {
        let cell = grid.cell_rect(x as u32, y as u32).shrink(1.0);
        painter.rect_stroke(
            cell,
            0.0,
            Stroke::new(3.0, Color32::BLACK),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            cell.shrink(1.0),
            0.0,
            Stroke::new(1.5, Color32::from_rgb(255, 80, 60)),
            egui::StrokeKind::Inside,
        );
    }
    // The square under the pointer, and whether it was clicked (client 4).
    hovered_cell(&resp, &grid).map(|(x, y)| {
        let at = Location::Room {
            region,
            room,
            x: x as u8,
            y: y as u8,
        };
        (at, resp.clicked())
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use crate::test_fixture as common;

    fn adventure() -> Adventure {
        let mut f = common::Fixture::new(acs_core::Platform::C64);
        f.header("DRAINS", "", "");
        acs_core::decode(&f.build()).expect("decodes").adventure
    }

    /// Encounters 3.5: a thing-82 door is drawn as an opening (the floor
    /// through it) on a wall square and as floor inside, never as its own
    /// picture; other items and walls as usual.
    #[test]
    fn an_area_door_is_an_opening_on_a_wall_and_floor_inside() {
        let mut f = common::Fixture::new(acs_core::Platform::C64);
        f.header("DOORS", "", "");
        f.thing(1, "GEM", [0x01, 3, 50, 5]);
        f.thing(82, "EXIT", [0x01, 4, 0, 0]);
        f.thing(127, "EMPTY FLOOR", [0x00, 1, 0, 0]);
        f.region(common::RegionSpec {
            name: "R",
            rooms: vec![common::RoomSpec {
                name: "A",
                w: 15,
                h: 10,
                wall: 9,
                items: vec![
                    (0, 5, 82, 0),
                    (7, 5, 82, 0),
                    (3, 3, 1, 0),
                    (6, 6, 1, 0),
                    (6, 6, 82, 0),
                ],
                ..Default::default()
            }],
            ..Default::default()
        });
        let a = acs_core::decode(&f.build()).expect("decodes").adventure;
        let reg = &a.regions[0];
        let r = &reg.rooms[0];
        let sc = RoomScene::new(reg, r);
        let pic = |x, y, door| square_picture(&a, reg, r, sc.square(x, y).unwrap(), door);
        let floor = scene::floor_picture(&a);
        let exit = scene::thing_picture(&a, 82);
        assert_ne!(floor, exit);
        // Wall square: an opening; inside: floor.
        assert_eq!(pic(0, 5, true), floor);
        assert_eq!(pic(7, 5, true), floor);
        // Not a door (outside an area): the item as usual.
        assert_eq!(pic(7, 5, false), exit);
        // A thing above the door shows; plain walls stay walls.
        assert_eq!(pic(6, 6, true), scene::thing_picture(&a, 1));
        assert_eq!(pic(0, 3, false), Some(r.wall_picture));
    }

    /// Feeds the clock `secs` seconds in frames of 1/50 s.
    fn run(w: &mut Walk, secs: f64) {
        for _ in 0..(secs * 50.0).round() as u32 {
            w.drain(0.02);
        }
    }

    #[test]
    fn the_bar_drains_a_step_every_354_frames() {
        let a = adventure();
        let mut w = Walk::new(&a, 3, Rules::default());
        let full = w.game.current_player().moves_left;
        assert!(full > 1);
        // Movement 2.4: the first step after 371 frames, then every 354.
        run(&mut w, 7.3);
        assert_eq!(w.game.current_player().moves_left, full);
        run(&mut w, 0.2);
        assert_eq!(w.game.current_player().moves_left, full - 1);
        assert_eq!(w.game.log(), [Command::Idle]);
        run(&mut w, 354.0 / PAL_HZ);
        assert_eq!(w.game.current_player().moves_left, full - 2);
        // A stall counts at most a quarter second.
        w.drain(60.0);
        assert_eq!(w.game.current_player().moves_left, full - 2);
        // The rest of the turn drains away and the next turn starts afresh.
        let turns = |w: &Walk| w.log.iter().filter(|(k, _, _)| *k == Kind::Turn).count();
        let before = turns(&w);
        run(&mut w, f64::from(full - 2) * 354.0 / PAL_HZ + 0.1);
        assert!(turns(&w) > before, "a new turn");
        assert_eq!(w.drained, 0);
        // The drain is in the log, so a save brings the same game back.
        let (_, text) = w.save_file(&a);
        assert_eq!(Walk::from_save(&a, &text).unwrap().game, w.game);
    }

    /// Creatures 2.2.7: SAVE GAME moves the kept save to the round's end;
    /// resuming goes back there and logs the button (2.2.6), which saves
    /// again at the new cycle's first visit.
    #[test]
    fn save_game_moves_the_restore_point() {
        let a = adventure();
        let mut w = Walk::new(&a, 3, Rules::default());
        // The turn goes on: the save comes at the round's end.
        w.apply(Command::SaveGame);
        assert!(w.save.log().is_empty());
        w.apply(Command::Wait);
        let kept = [Command::SaveGame, Command::Wait];
        assert_eq!(w.save.log(), kept);
        assert_eq!(w.restore_target().log().len(), 2);
        w.apply(Command::Wait);
        w.resume();
        assert_eq!(w.game.log(), [Command::SaveGame, Command::Wait, Command::Restore]);
        assert_eq!(w.game.save_point(), 3);
        assert_eq!(w.restore_target().log().len(), 3);
        // A save file of the resumed walk replays to it.
        let (_, text) = w.save_file(&a);
        assert_eq!(Walk::from_save(&a, &text).unwrap().game, w.game);
        assert_eq!(parse_commands("save").unwrap(), [Command::SaveGame]);
        // The menu's REST is Wait (magic 5.6).
        assert_eq!(
            parse_commands("rest,wait").unwrap(),
            [Command::Wait, Command::Wait]
        );
    }

    #[test]
    fn new_log_lines_are_announced_once_even_past_the_trim() {
        let a = adventure();
        let mut w = Walk::new(&a, 3, Rules::default());
        w.take_unannounced(true);
        w.note("one".into());
        w.note("two".into());
        assert_eq!(w.take_unannounced(true), ["one", "two"]);
        assert!(w.take_unannounced(true).is_empty());
        for i in 0..LOG_MAX + 3 {
            w.note(format!("line {i}"));
        }
        w.record(&[]);
        let got = w.take_unannounced(true);
        assert_eq!(
            got.last().map(String::as_str),
            Some(format!("line {}", LOG_MAX + 2).as_str())
        );
        assert_eq!(got.len(), LOG_MAX);
    }

    #[test]
    fn a_long_message_scrolls_to_its_top_then_the_next_lines_to_the_bottom() {
        let a = adventure();
        let mut w = Walk::new(&a, 3, Rules::default());
        w.note("before".into());
        let at = w.trimmed + w.log.len();
        w.record(&[
            Event::LongMessage {
                number: 1,
                text: "TITLE\nbody".into(),
            },
            Event::Music { number: 3 },
        ]);
        assert_eq!(w.log_jump, Some(LogJump::Top(at, JUMP_FRAMES)));
        // Drawn once: held there, so the log can be scrolled by hand.
        w.log_jump = Some(LogJump::Held);
        w.record(&[]);
        assert_eq!(w.log_jump, Some(LogJump::Held));
        w.record(&[Event::Music { number: 4 }]);
        assert_eq!(w.log_jump, Some(LogJump::Bottom));
        assert_eq!(
            paragraphs(
                "TITLE

one two
three


end"
            ),
            "TITLE

one two three

end"
        );
    }

    #[test]
    fn music_events_become_cues_and_a_replays_are_dropped() {
        let a = adventure();
        let mut w = Walk::new(&a, 3, Rules::default());
        w.record(&[Event::Music { number: 14 }, Event::Music { number: 3 }]);
        assert_eq!(w.take_cues(), [14, 3]);
        assert!(w.take_cues().is_empty());
        w.record(&[Event::Music { number: 20 }]);
        let (_, text) = w.save_file(&a);
        assert!(Walk::from_save(&a, &text).unwrap().take_cues().is_empty());
    }

    #[test]
    fn casts_parse_a_target_or_a_square() {
        let cast = |at, target| Command::Cast {
            thing: 33,
            at,
            target,
        };
        assert_eq!(
            parse_commands("cast:33,cast:33:c2,cast:33:4:5").unwrap(),
            [
                cast(None, None),
                cast(None, Some(Who::Creature { region: 0, slot: 1 })),
                cast(Some((4, 5)), None),
            ]
        );
        assert_eq!(
            parse_commands("use:40:2:3").unwrap(),
            [Command::Use {
                thing: 40,
                at: Some((2, 3)),
                target: None
            }]
        );
        assert!(parse_commands("cast:33:4").is_err());
    }

    /// One region with one room 10 x 7 (inside 1..8 x 1..5); the player
    /// on its square 3,3.
    pub(crate) fn in_a_room() -> Walk {
        use acs_core::layout::world_map as wm;
        let mut f = common::Fixture::new(acs_core::Platform::Pc);
        f.header("CLICKS", "", "");
        f.thing(127, "EMPTY FLOOR", [0x00, 1, 0, 0]);
        f.region(common::RegionSpec {
            name: "HALL",
            rooms: vec![common::RoomSpec {
                name: "HALL",
                w: 10,
                h: 7,
                wall: 12,
                ..Default::default()
            }],
            ..Default::default()
        });
        let w = f.l.world_map;
        f.put(w + wm::TERRAIN, &[1 | 1 << 6, 0]);
        let a = acs_core::decode(&f.build()).expect("decodes").adventure;
        let mut walk = Walk::new(&a, 1, Rules::default());
        walk.place(sq(3, 3));
        walk
    }

    fn sq(x: u8, y: u8) -> Location {
        Location::Room {
            region: 1,
            room: 0,
            x,
            y,
        }
    }

    fn last(w: &Walk) -> Option<&Command> {
        w.game.log().last()
    }

    /// A room with a store on (4,3), stocking one gem (thing 1, value 50);
    /// the player west of it with 100 gold and a sword (thing 33).
    fn by_a_store() -> Walk {
        use acs_core::layout::world_map as wm;
        let mut f = common::Fixture::new(acs_core::Platform::Pc);
        f.header("SHOP", "", "");
        f.thing(1, "GEM", [0x01, 1, 50, 5]);
        f.thing(33, "SWORD", [0x04, 5, 10, 0]);
        f.extended(None, 0, [5, 0, 20 | 0x40]);
        f.thing(GOLD as usize, "GOLD", [0x01, 0, 1, 9]);
        f.thing(83, "STORE", [0x0C, 6, 0, 0]);
        f.thing(127, "EMPTY FLOOR", [0x00, 1, 0, 0]);
        let mut stock = [0u8; 14];
        stock[0] = 1 << 6;
        f.region(common::RegionSpec {
            name: "SHOP",
            rooms: vec![common::RoomSpec {
                name: "SHOP",
                w: 10,
                h: 7,
                wall: 12,
                items: vec![(4, 3, 83, 0)],
                ..Default::default()
            }],
            store: stock,
            ..Default::default()
        });
        let w = f.l.world_map;
        f.put(w + wm::TERRAIN, &[1 | 1 << 6, 0]);
        let a = acs_core::decode(&f.build()).expect("decodes").adventure;
        let setup = acs_engine::PlayerSetup {
            speed: 6,
            gold: 100,
            possessions: vec![33],
            ..Default::default()
        };
        let (mut g, _) = Game::new(a, 1, Rules::default(), setup);
        g.place(0, sq(3, 3));
        Walk::with(g.clone(), g)
    }

    /// Stores 3, 4, 5.2: the stick walks the store screen and pushes into
    /// shelves and exits; the button buys, sells and leaves; the engine
    /// sees only Buy, Sell and Leave.
    #[test]
    fn the_store_screen_walks_buys_sells_and_leaves() {
        use store::Prompt;
        let mut w = by_a_store();
        w.key(Command::Move { dir: Dir::E });
        assert!(w.screen_open());
        assert_eq!(w.screen.at, acs_engine::stores::ENTRY);
        assert_eq!(w.screen.prompt, Prompt::Welcome);
        // The gem's place is 6,6, south-west of the entry.
        w.key(Command::Move { dir: Dir::SW });
        assert_eq!(w.screen.prompt, Prompt::Offer(1));
        assert_eq!(w.screen.at, (7, 5), "a push into a shelf doesn't move");
        w.key(Command::Wait);
        assert_eq!(last(&w), Some(&Command::Buy { thing: 1 }));
        assert_eq!(w.game.current_player().gold, 50);
        assert!(matches!(w.screen.prompt, Prompt::Said(_)));
        w.key(Command::Wait);
        assert_eq!(w.screen.prompt, Prompt::Welcome);
        // Sold out: its place now says so.
        w.key(Command::Move { dir: Dir::SW });
        assert_eq!(w.screen.prompt, Prompt::OutOfStock);
        w.key(Command::Wait);
        // The button at the first prompt offers the goods in thing order;
        // the stick skips one.
        w.key(Command::Wait);
        assert_eq!(w.screen.prompt, Prompt::Selling { thing: 1, skipped: 0 });
        w.key(Command::Move { dir: Dir::N });
        assert_eq!(
            w.screen.prompt,
            Prompt::Selling {
                thing: 33,
                skipped: 0
            }
        );
        w.key(Command::Wait);
        assert_eq!(last(&w), Some(&Command::Sell { thing: 33 }));
        assert_eq!(w.screen.prompt, Prompt::Welcome, "after the last good");
        // West along the cross aisle, up to row 4, into the exit.
        for _ in 0..6 {
            w.key(Command::Move { dir: Dir::W });
        }
        w.key(Command::Move { dir: Dir::N });
        assert_eq!(w.screen.at, (1, 4));
        w.key(Command::Move { dir: Dir::W });
        assert_eq!(w.screen.prompt, Prompt::Exit);
        w.key(Command::Wait);
        assert_eq!(last(&w), Some(&Command::LeaveStore));
        assert!(w.game.store_visit().is_none());
        assert_eq!(w.game.log().len(), 4, "the walk itself sent nothing");
    }

    /// Options > Simplify shops: no store screen, so a step leaves the
    /// store as the engine says (stores 3.8).
    #[test]
    fn simplified_shops_leave_on_a_step() {
        let mut w = by_a_store();
        w.simple_shops = true;
        w.key(Command::Move { dir: Dir::E });
        assert!(w.game.store_visit().is_some() && !w.screen_open());
        w.key(Command::Move { dir: Dir::W });
        assert!(w.game.store_visit().is_none());
    }

    /// Client 4: a click beside the player is a step; its own square and
    /// farther squares, and squares of another room, send nothing.
    #[test]
    fn a_click_beside_the_player_steps_there() {
        let mut w = in_a_room();
        for at in [
            sq(3, 3),
            sq(5, 3),
            Location::World { x: 4, y: 3 },
            Location::Room {
                region: 1,
                room: 1,
                x: 4,
                y: 3,
            },
        ] {
            w.click(at);
            assert_eq!(last(&w), None, "{at:?}");
        }
        w.click(sq(4, 2));
        assert_eq!(last(&w), Some(&Command::Move { dir: Dir::NE }));
    }

    /// Client 4: with a drop waiting, the own square drops it there and a
    /// square beside it that way.
    #[test]
    fn a_click_places_a_waiting_drop() {
        let mut w = in_a_room();
        w.pending_drop = Some(5);
        w.click(sq(3, 3));
        assert_eq!(last(&w), Some(&Command::Drop { thing: 5, dir: None }));
        w.pending_drop = Some(5);
        w.click(sq(2, 3));
        assert_eq!(
            last(&w),
            Some(&Command::Drop {
                thing: 5,
                dir: Some(Dir::W)
            })
        );
        assert!(!w.waiting());
    }

    /// Client 4: the cursor follows the pointer onto inside squares only;
    /// a click on one sends the command there, a wall does nothing.
    #[test]
    fn the_target_cursor_follows_the_pointer_and_a_click_sends_it() {
        let mut w = in_a_room();
        assert!(w.start_aim(Aim::Cast(33)));
        w.hover(sq(8, 5));
        assert_eq!(w.pending_aim, Some((Aim::Cast(33), (8, 5))));
        w.hover(sq(9, 5));
        assert_eq!(w.pending_aim, Some((Aim::Cast(33), (8, 5))));
        w.click(sq(0, 0));
        assert_eq!(last(&w), None);
        w.click(sq(7, 1));
        assert_eq!(
            last(&w),
            Some(&Command::Cast {
                thing: 33,
                target: None,
                at: Some((7, 1))
            })
        );
        assert!(!w.waiting());
        // FIRE's cursor is the same one.
        w.start_fire(None, true);
        w.click(sq(1, 5));
        assert_eq!(
            last(&w),
            Some(&Command::Fire {
                target: Some((1, 5)),
                weapon: None
            })
        );
    }

    /// Client 4: on the map a step can cross the wraparound.
    #[test]
    fn map_offsets_take_the_short_way_round_where_it_wraps() {
        let at = |x, y| Location::World { x, y };
        assert_eq!(offset(at(0, 0), at(39, 1), (40, 40), true), Some((-1, 1)));
        assert_eq!(offset(at(0, 0), at(39, 1), (40, 40), false), Some((39, 1)));
        assert_eq!(offset(at(39, 39), at(0, 0), (40, 40), true), Some((1, 1)));
        assert_eq!(offset(at(5, 5), sq(5, 5), (40, 40), true), None);
        // A map wider than it is tall wraps on each axis by its own size.
        assert_eq!(offset(at(0, 0), at(9, 5), (10, 6), true), Some((-1, -1)));
    }

    /// Client 4: a map that doesn't wrap and is smaller than the window is
    /// shown once, centred, its own width wide (First Voyage's 10 x 6 map
    /// was drawn 6 wide and repeated, hiding the cave at 7,1).
    #[test]
    fn a_small_map_that_does_not_wrap_is_shown_once_and_whole() {
        let win = MapWindow::new((10, 6), false, (6, 2), (15, 10));
        let shown: Vec<(u8, u8)> = (0..10)
            .flat_map(|j| (0..15).map(move |i| (i, j)))
            .filter_map(|(i, j)| win.square(i, j))
            .collect();
        assert_eq!(shown.len(), 60, "every square once");
        assert!(shown.contains(&(7, 1)));
        // Centred: 2 empty columns left of it, 2 empty rows above.
        assert_eq!(win.square(2, 2), Some((0, 0)));
        assert_eq!(win.square(1, 2), None);
        assert_eq!(win.square(12, 7), None);
        // The player at 6,2 is drawn on 6,2, and clicking there finds it.
        let (i, j) = win.cell((6, 2)).unwrap();
        assert_eq!(win.square(i, j), Some((6, 2)));
    }

    /// Client 4: a large map that doesn't wrap scrolls with the player and
    /// stops at its edges; one that wraps centres on the player.
    #[test]
    fn the_map_window_follows_the_player() {
        let edge = MapWindow::new((40, 30), false, (39, 0), (15, 10));
        assert_eq!(edge.square(14, 0), Some((39, 0)));
        assert_eq!(edge.cell((39, 0)), Some((14, 0)));
        let wraps = MapWindow::new((40, 30), true, (0, 0), (15, 10));
        assert_eq!(wraps.cell((0, 0)), Some((7, 5)));
        assert_eq!(wraps.square(0, 0), Some((33, 25)));
    }

    /// Show more details off (client 3.4): chances and a creature's moves
    /// left out, a creature's ratings and spells' insides hidden, a
    /// spell's message kept; on, every line in full.
    #[test]
    fn plain_lines_leave_out_what_a_player_would_not_know() {
        let me = Who::Player { player: 0 };
        let crab = Who::Creature { region: 2, slot: 0 };
        let blow = Event::Blow {
            by: me,
            target: crab,
            counter: false,
            chance: 30,
            outcome: acs_engine::BlowOutcome::Miss,
        };
        let p = plain(&blow, "SAILOR misses SHORE CRAB (30%).");
        assert_eq!(p, Plain::Text("SAILOR misses SHORE CRAB.".into()));
        assert_eq!(
            p.shown("SAILOR misses SHORE CRAB (30%).", true),
            Some("SAILOR misses SHORE CRAB (30%).")
        );
        assert_eq!(
            without_paren("SAILOR casts SEA CHANT (90% chance, 3 Power): it works.", |p| p
                .contains('%')),
            Plain::Text("SAILOR casts SEA CHANT: it works.".into())
        );
        let turn = Event::CreatureTurn {
            region: 2,
            slot: 0,
            moves: 0,
        };
        assert_eq!(
            plain(&turn, "SHORE CRAB's turn (0 moves)."),
            Plain::Text("SHORE CRAB's turn.".into())
        );
        let theirs = Event::StatChanged {
            who: crab,
            stat: Stat::LifeForce,
            from: 6,
            to: 0,
        };
        assert_eq!(
            plain(&theirs, "SHORE CRAB's Life Force goes from 6 to 0."),
            Plain::Hidden
        );
        assert_eq!(Plain::Hidden.shown("x", false), None);
        let mine = Event::StatChanged {
            who: me,
            stat: Stat::LifeForce,
            from: 11,
            to: 17,
        };
        assert_eq!(
            plain(&mine, "SAILOR's Life Force goes from 11 to 17."),
            Plain::Same
        );
        // Nothing to leave out: the line as it is.
        assert_eq!(
            without_paren("SAILOR attacks SHORE CRAB (2 blows).", |p| p.contains('%')),
            Plain::Same
        );
    }

    /// The log names a player who retires last by name, though the engine
    /// clears every record once nobody is left (magic 7.4).
    #[test]
    fn the_last_player_to_retire_is_named_in_the_log() {
        let mut w = in_a_room();
        w.apply(Command::Retire { save: true });
        w.apply(Command::Wait);
        assert!(w.game.is_over());
        let lines: Vec<&str> = w.log.iter().map(|(_, l, _)| l.as_str()).collect();
        assert!(
            lines.iter().any(|l| l.starts_with("PLAYER 1 retires")),
            "{lines:#?}"
        );
        assert!(!lines.iter().any(|l| l.contains("player 1")), "{lines:#?}");
    }

    /// Characters 3.1: the adventure's own roster, as its disk holds it, is
    /// offered; one that rejoins comes back as saved, where it was saved,
    /// leaves the list (in a loaded game too) and is not taken for a
    /// character on the kept list.
    #[test]
    fn the_disks_own_roster_can_rejoin() {
        let mut f = common::Fixture::new(acs_core::Platform::Pc);
        f.header("CLICKS", "", "");
        f.thing(127, "EMPTY FLOOR", [0x00, 1, 0, 0]);
        f.region(common::RegionSpec {
            name: "HALL",
            rooms: vec![common::RoomSpec {
                name: "HALL",
                w: 10,
                h: 7,
                wall: 12,
                ..Default::default()
            }],
            ..Default::default()
        });
        f.put(
            f.l.world_map + acs_core::layout::world_map::TERRAIN,
            &[1 | 1 << 6, 0],
        );
        let mut rec = common::creature_record(20, 0, 3);
        (rec[0x0D], rec[0x0E], rec[0x10]) = (5, 2, 1 << 4);
        rec[0x12] = 200;
        f.retired(1, "", rec);
        f.retired(2, "U", rec);
        let a = acs_core::decode(&f.build()).expect("decodes").adventure;
        let mut w = Walk::new(&a, 1, Rules::default());
        w.place(sq(3, 3));
        assert_eq!(w.roster.disk.len(), 1);
        let player = Box::new(w.roster.disk[0].clone());
        assert_eq!(player.name, "U");
        w.apply(Command::Rejoin { player });
        for _ in 0..4 {
            if w.roster.joining.is_none() {
                break;
            }
            w.apply(Command::Wait);
        }
        let u = w.game.players().iter().find(|p| p.name == "U").expect("joined");
        assert_eq!((u.at, u.gold, u.constitution), (sq(5, 2), 200, 20));
        assert!(w.roster.disk.is_empty(), "{:?}", w.roster);
        assert!(w.take_rejoined().is_empty(), "not the kept list's");
        let (_, text) = w.save_file(w.game.adventure());
        let loaded = Walk::from_save(w.game.adventure(), &text).expect("loads");
        assert!(loaded.roster.disk.is_empty());
    }

    /// Characters 7.3, 7.6: a character retired with Save is kept, shown as
    /// retired, found again in a loaded game, and can come back in.
    #[test]
    fn a_saved_character_can_rejoin_and_survives_a_load() {
        let mut w = in_a_room();
        w.apply(Command::Retire { save: true });
        w.apply(Command::Wait);
        assert!(w.game.is_over());
        assert_eq!(w.roster.saved.len(), 1);
        assert_eq!(w.roster.gone, vec![0]);
        // A load rebuilds the roster by replay.
        let (_, text) = w.save_file(w.game.adventure());
        let loaded = Walk::from_save(w.game.adventure(), &text).expect("loads");
        assert_eq!(loaded.roster.saved, w.roster.saved);
        assert_eq!(loaded.roster.gone, vec![0]);
        // Rejoining takes the character off the list once it is in.
        let player = Box::new(w.roster.saved[0].clone());
        let place = player.at;
        w.apply(Command::Rejoin { player });
        for _ in 0..3 {
            if w.roster.joining.is_none() {
                break;
            }
            w.apply(Command::Wait);
        }
        assert!(!w.game.is_over());
        assert!(w.roster.saved.is_empty(), "{:?}", w.roster);
        assert!(w.roster.gone.is_empty());
        assert_eq!(w.game.players()[0].name, "PLAYER 1");
        assert_eq!(w.game.players()[0].at, place, "back where it retired");
        assert!(Roster::of(&w.game).saved.is_empty());
        // The kept list (characters 3.1) hears of it, once.
        assert_eq!(w.take_rejoined(), ["PLAYER 1"]);
        assert!(w.take_rejoined().is_empty());
    }

    /// Characters 3.2-3.4: a character saved in another adventure joins
    /// at the start with its ratings, nothing carried and 1,000 gold, and
    /// leaves the list once it is in.
    #[test]
    fn a_character_from_another_adventure_joins_as_a_stranger() {
        let mut w = in_a_room();
        let mut p = w.game.players()[0].clone();
        p.name = "VISITOR".into();
        p.strength = 17;
        p.gold = 300;
        p.possessions = vec![1];
        let c = SavedCharacter {
            adventure: "elsewhere".into(),
            adventure_name: "ELSEWHERE".into(),
            player: p,
        };
        w.others = vec![c.clone()];
        w.add_other(c.clone());
        for _ in 0..3 {
            if w.pending_other.is_none() {
                break;
            }
            w.apply(Command::Wait);
        }
        assert_eq!(w.take_joined_other(), Some(c));
        assert!(w.others.is_empty());
        let v = w
            .game
            .players()
            .iter()
            .find(|p| p.name == "VISITOR")
            .expect("joined");
        assert_eq!((v.strength, v.gold), (17, 1_000));
        assert!(v.possessions.is_empty());
        assert!(
            matches!(v.at, Location::World { .. }),
            "on the map, not where it was"
        );
    }

    /// A drop or cursor waiting when the turn ends is dropped with it: the
    /// next turn's keys are that turn's player's own.
    #[test]
    fn a_waiting_drop_or_cursor_ends_with_the_turn() {
        let mut w = in_a_room();
        w.pending_drop = Some(GOLD);
        w.apply(Command::Wait);
        assert_eq!(w.pending_drop, None);
        assert!(w.start_aim(Aim::Fire(None)));
        w.apply(Command::Wait);
        assert_eq!(w.pending_aim, None);
    }

    /// Two presses that arrive in one frame are two commands, in order.
    #[test]
    fn every_key_press_in_a_frame_counts() {
        let ctx = egui::Context::default();
        let press = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let input = egui::RawInput {
            events: vec![press(Key::ArrowUp), press(Key::ArrowLeft), press(Key::Space)],
            ..Default::default()
        };
        let mut got = Vec::new();
        let mut keys = KeyRepeat::default();
        let mut out = ctx.run_ui(input, |ui| got = key_commands(ui.ctx(), &mut keys));
        out.textures_delta.clear();
        assert_eq!(
            got,
            vec![
                Command::Move { dir: Dir::N },
                Command::Move { dir: Dir::W },
                Command::Wait
            ]
        );
    }

    /// Client 4: a held key's system repeats rest no more turns, and step
    /// at the gamepad's pace (0.35 s, then every 0.18 s).
    #[test]
    fn held_keys_repeat_at_the_pads_pace_and_rest_once() {
        let ctx = egui::Context::default();
        let key = |key, repeat| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::NONE,
        };
        let mut keys = KeyRepeat::default();
        let mut frame = |time: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut got = Vec::new();
            let mut out = ctx.run_ui(input, |ui| got = key_commands(ui.ctx(), &mut keys));
            out.textures_delta.clear();
            got
        };
        let n = Command::Move { dir: Dir::N };
        assert_eq!(
            frame(0.0, vec![key(Key::ArrowUp, false)]),
            std::slice::from_ref(&n)
        );
        assert!(frame(0.1, vec![key(Key::ArrowUp, true)]).is_empty());
        assert!(frame(0.3, vec![key(Key::ArrowUp, true)]).is_empty());
        assert_eq!(
            frame(0.36, vec![key(Key::ArrowUp, true)]),
            std::slice::from_ref(&n)
        );
        assert!(frame(0.45, vec![key(Key::ArrowUp, true)]).is_empty());
        assert_eq!(frame(0.55, vec![key(Key::ArrowUp, true)]), [n]);
        assert_eq!(
            frame(1.0, vec![key(Key::Space, false), key(Key::Space, true)]),
            [Command::Wait]
        );
        assert!(frame(1.2, vec![key(Key::Space, true)]).is_empty());
    }

    /// Client 4: a waiting drop or cursor goes when another command is
    /// sent; the drain's Idle keeps it.
    #[test]
    fn another_command_drops_a_waiting_drop_or_cursor() {
        let mut w = in_a_room();
        w.pending_drop = Some(GOLD);
        w.apply(Command::Idle);
        assert_eq!(w.pending_drop, Some(GOLD));
        w.apply(Command::SaveGame);
        assert_eq!(w.pending_drop, None);
        assert!(w.start_aim(Aim::Fire(None)));
        w.apply(Command::Ready { thing: 1 });
        assert_eq!(w.pending_aim, None);
        // A room change drops it too, whatever brought it.
        assert!(w.start_aim(Aim::Fire(None)));
        w.record(&[Event::EnteredWorldMap { player: 0 }]);
        assert!(!w.waiting());
    }

    /// Characters 6.4: one add a round, whoever asked it; the round's
    /// first add of any kind holds the others back, and a stranger whose
    /// add was dropped for another's is no longer waiting.
    #[test]
    fn one_add_waits_a_round_whichever_button_asked_it() {
        let mut w = in_a_room();
        w.apply(Command::CreatePlayer {
            name: "ANNA".into(),
            picture: None,
        });
        assert_eq!(w.game.pending_add().map(|n| n.name()), Some("ANNA"));
        let mut p = w.game.players()[0].clone();
        p.name = "VISITOR".into();
        let c = SavedCharacter {
            adventure: "elsewhere".into(),
            adventure_name: "ELSEWHERE".into(),
            player: p,
        };
        w.add_other(c.clone());
        assert!(w.pending_other.is_none(), "not asked while an add waits");
        assert_eq!(w.game.log().len(), 1);
        // Asked anyway (another source): any join clears it.
        w.pending_other = Some(c);
        for _ in 0..4 {
            w.apply(Command::Wait);
        }
        assert!(w.game.players().iter().any(|p| p.name == "ANNA"));
        assert!(w.pending_other.is_none());
        assert!(w.take_joined_other().is_none());
    }

    /// A resume rebuilds the roster (characters 7.1): a Rejoin asked after
    /// the save point is no longer waiting, and the retired character is
    /// still on the list once.
    #[test]
    fn a_resume_rebuilds_the_roster() {
        let mut w = in_a_room();
        w.apply(Command::CreatePlayer {
            name: "ANNA".into(),
            picture: None,
        });
        for _ in 0..4 {
            if w.game.players().len() > 1 {
                break;
            }
            w.apply(Command::Wait);
        }
        assert_eq!(w.game.players().len(), 2);
        // One retires with Save: the round's end saves (creatures 2.2.7).
        w.apply(Command::Retire { save: true });
        for _ in 0..6 {
            if !w.roster.saved.is_empty() {
                break;
            }
            w.apply(Command::Wait);
        }
        assert_eq!(w.roster.saved.len(), 1);
        let player = Box::new(w.roster.saved[0].clone());
        w.apply(Command::Rejoin { player });
        assert!(w.roster.joining.is_some() && w.game.pending_add().is_some());
        w.resume();
        assert!(w.game.pending_add().is_none());
        assert!(w.roster.joining.is_none(), "{:?}", w.roster);
        assert_eq!(w.roster.saved.len(), 1);
        assert_eq!(w.roster.saved, Roster::of(&w.game).saved);
    }

    /// Client 4.1: while selling, only a click beside the player skips.
    #[test]
    fn a_click_across_the_store_does_not_skip_a_sale() {
        use store::Prompt;
        let mut w = by_a_store();
        w.key(Command::Move { dir: Dir::E });
        assert!(w.screen_open());
        assert!(!w.fire_ready(), "no FIRE on the store screen");
        w.key(Command::Wait);
        assert_eq!(
            w.screen.prompt,
            Prompt::Selling {
                thing: 33,
                skipped: 0
            }
        );
        w.store_ask(store::Ask::Square(1, 4));
        assert_eq!(
            w.screen.prompt,
            Prompt::Selling {
                thing: 33,
                skipped: 0
            }
        );
        let (x, y) = w.screen.at;
        w.store_ask(store::Ask::Square(x, y - 1));
        assert_eq!(w.screen.prompt, Prompt::Welcome, "skipped past the last good");
    }

    /// Simplified shops: Escape's LeaveStore works there too (client 4.1).
    #[test]
    fn leave_store_from_the_list() {
        let mut w = by_a_store();
        w.simple_shops = true;
        w.key(Command::Move { dir: Dir::E });
        assert!(w.game.store_visit().is_some());
        w.apply(Command::LeaveStore);
        assert!(w.game.store_visit().is_none());
    }
}
