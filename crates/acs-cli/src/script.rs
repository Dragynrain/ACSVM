// SPDX-License-Identifier: GPL-3.0-or-later

//! The playthrough script of `acs play` (`docs/play.md`): a header of
//! `player N key=value ...` lines, then one step a line, `#` comments.

use acs_core::model::{Adventure, MagicDefense, ThingId, ThingKind};
use acs_engine::characters::{fold_key, name_refused};
use acs_engine::inventory::{carriable, GOLD_LIMIT};
use acs_engine::{Dir, PlayerSetup, MAX_PLAYERS, NAME_MAX};

/// Who a step is for: a player index (0-based) or every player in turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sel {
    One(usize),
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    Ge,
    Le,
    Gt,
    Lt,
    Eq,
}

impl Cmp {
    pub fn holds(self, a: u8, b: u8) -> bool {
        match self {
            Cmp::Ge => a >= b,
            Cmp::Le => a <= b,
            Cmp::Gt => a > b,
            Cmp::Lt => a < b,
            Cmp::Eq => a == b,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Cmp::Ge => ">=",
            Cmp::Le => "<=",
            Cmp::Gt => ">",
            Cmp::Lt => "<",
            Cmp::Eq => "==",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// Region, room, x, y; region 0 room 0 is the world map.
    At(u8, u8, u8, u8),
    Owns(ThingId, bool),
    Message(u16),
    Alive,
    Dead,
    /// The adventure won (winning 4), by this player.
    Won,
    Life(Cmp, u8),
    /// In an encounter area (that one, 1..=4, when given).
    Area(Option<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    As(Sel),
    /// The `bool`s of the walking steps: `avoid-takes` was given.
    Walk {
        x: u8,
        y: u8,
        avoid: bool,
        /// `encounter`: drawn into an encounter area on the way.
        encounter: bool,
    },
    Door(u8, u8, bool),
    Goto {
        region: u8,
        room: u8,
        at: Option<(u8, u8)>,
        avoid: bool,
    },
    Take(u8, u8, bool),
    Bump(u8, u8, bool),
    Attack(u8, u8, Option<u32>),
    Fire(u8, u8, Option<u32>),
    Use(ThingId, Option<(u8, u8)>),
    Cast(ThingId, Option<(u8, u8)>),
    Drop(ThingId, Option<Dir>),
    Ready(ThingId),
    Wait(u32),
    Idle(u32),
    Buy(ThingId),
    Sell(ThingId),
    Leave,
    Save,
    Retire(bool),
    Restore,
    Expect(Expect),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// 1-based line in the script file.
    pub line: usize,
    pub text: String,
    pub action: Action,
}

#[derive(Debug, Clone)]
pub struct Script {
    /// Player setups by 0-based index, as the header gave them.
    pub players: Vec<(usize, PlayerSetup)>,
    pub steps: Vec<Step>,
}

impl Script {
    /// The game's players (play.md 1): `--players` or the highest
    /// `player N` of the header, whichever is more.
    pub fn count(&self, players: usize) -> usize {
        let declared = self.players.iter().map(|(n, _)| n + 1).max().unwrap_or(1);
        players.max(declared).clamp(1, MAX_PLAYERS)
    }
}

/// The default player: a sturdy test character, not a rolled one.
pub fn sturdy(index: usize) -> PlayerSetup {
    PlayerSetup {
        name: format!("PLAYER {}", index + 1),
        speed: 7,
        strength: 15,
        constitution: 20,
        life_force: 20,
        dexterity: 15,
        wisdom: 15,
        size: 12,
        dodge: 40,
        parry: 40,
        armor_skill: 40,
        melee: 40,
        missile: 30,
        ..PlayerSetup::default()
    }
}

/// Splits a line into words; `"..."` keeps spaces inside one word (and
/// may sit after `key=`).
/// `line` up to its first `#` outside quotes: a comment, so `name="A#1"`
/// keeps its `#`.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

fn words(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return Err("unclosed quote".into());
    }
    if any {
        out.push(cur);
    }
    Ok(out)
}

fn num<T: std::str::FromStr>(s: &str, what: &str) -> Result<T, String> {
    s.parse().map_err(|_| {
        if s.parse::<i128>().is_ok() {
            format!("{what} {s} is out of range")
        } else {
            format!("{what} should be a number, not \"{s}\"")
        }
    })
}

/// A whole number in `lo..=hi`.
fn ranged(s: &str, what: &str, lo: u32, hi: u32) -> Result<u32, String> {
    let n: i128 = num(s, what)?;
    if n < i128::from(lo) || n > i128::from(hi) {
        return Err(format!("{what} {s} is out of range ({lo}..={hi})"));
    }
    Ok(n as u32)
}

/// A header rating in `lo..=hi`.
fn rating(s: &str, what: &str, lo: u8, hi: u8) -> Result<u8, String> {
    ranged(s, what, lo.into(), hi.into()).map(|n| n as u8)
}

/// The keys the C64's name entry puts down as a space (characters 5.3).
/// Any other character that folds to a space has no key of its own, so
/// the engine would quietly make it a space (5.7).
const SPACE_KEYS: &str = " @#$%()<>[]";

/// A name as the engine takes it (characters 5): at most [`NAME_MAX`]
/// characters, each one a C64 key types, and not three spaces at the
/// start (asked for again, 5.6; the engine refuses it, 5.8).
fn name(v: &str) -> Result<String, String> {
    if v.chars().count() > NAME_MAX {
        return Err(format!("name \"{v}\" is longer than {NAME_MAX}"));
    }
    if let Some(c) = v.chars().find(|&c| fold_key(c) == ' ' && !SPACE_KEYS.contains(c)) {
        return Err(format!(
            "name \"{v}\" has {c:?}, which no C64 key types (characters 5.3)"
        ));
    }
    if name_refused(v) {
        return Err(format!(
            "name \"{v}\" starts with three spaces, which the game refuses (characters 5.6)"
        ));
    }
    Ok(v.to_string())
}

/// The highest Constitution (and Life Force) a player slot holds: the
/// slot's first byte keeps magic defense in its top two bits (characters,
/// words used).
const CONSTITUTION_MAX: u8 = 63;

/// A thing a player can start with: one a player can carry, not a floor,
/// wall, obstacle, space, portal or store.
fn possession(adv: &Adventure, word: &str) -> Result<ThingId, String> {
    let t = thing(adv, &[word.to_string()])?;
    let kind = &adv.things[t as usize - 1].kind;
    if !carriable(kind) {
        return Err(format!(
            "{word} is a {}, which a player can't carry",
            kind.type_name()
        ));
    }
    Ok(t)
}

/// A master thing by number or by name (case-insensitive).
pub fn thing(adv: &Adventure, words: &[String]) -> Result<ThingId, String> {
    if words.is_empty() {
        return Err("a thing is missing".into());
    }
    let text = words.join(" ");
    if let Ok(n) = text.parse::<ThingId>() {
        return match adv.things.get((n as usize).wrapping_sub(1)) {
            Some(t) if n >= 1 && matches!(t.kind, ThingKind::Undefined) => {
                Err(format!("thing {n} is not defined in this adventure"))
            }
            Some(_) if n >= 1 => Ok(n),
            _ => Err(format!("there is no thing {n} (1..={})", adv.things.len())),
        };
    }
    let want = text.trim().to_ascii_uppercase();
    adv.things
        .iter()
        .filter(|t| !matches!(t.kind, ThingKind::Undefined))
        .find(|t| t.name.trim().to_ascii_uppercase() == want)
        .map(|t| t.number)
        .ok_or_else(|| format!("no thing is named \"{text}\""))
}

fn dir(s: &str) -> Option<Dir> {
    Some(match s.to_ascii_lowercase().as_str() {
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

fn xy(w: &[String]) -> Result<(u8, u8), String> {
    match w {
        [x, y] => Ok((num(x, "X")?, num(y, "Y")?)),
        _ => Err("expected X Y".into()),
    }
}

/// THING [X Y]: the last two words are the square when both are numbers
/// and a thing is left before them.
fn thing_at(adv: &Adventure, w: &[String]) -> Result<(ThingId, Option<(u8, u8)>), String> {
    if w.len() >= 3 {
        let (a, b) = (&w[w.len() - 2], &w[w.len() - 1]);
        if let (Ok(x), Ok(y)) = (a.parse::<u8>(), b.parse::<u8>()) {
            return Ok((thing(adv, &w[..w.len() - 2])?, Some((x, y))));
        }
    }
    Ok((thing(adv, w)?, None))
}

fn count(w: &[String]) -> Result<u32, String> {
    match w {
        [] => Ok(1),
        [n] => num(n, "N"),
        _ => Err("expected at most one count".into()),
    }
}

fn setup(adv: &Adventure, w: &[String]) -> Result<(usize, PlayerSetup), String> {
    let n: usize = num(w.first().ok_or("player needs a number")?, "player number")?;
    if !(1..=acs_engine::MAX_PLAYERS).contains(&n) {
        return Err(format!(
            "player number {n} is not 1..={}",
            acs_engine::MAX_PLAYERS
        ));
    }
    let mut s = sturdy(n - 1);
    let mut life_given = None;
    for kv in &w[1..] {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| format!("\"{kv}\" is not key=value"))?;
        let k = k.to_ascii_lowercase();
        let b = |v: &str| rating(v, &k, 0, u8::MAX);
        match k.as_str() {
            "name" => s.name = name(v)?,
            // A Speed 0 character cannot move (movement 2.8): its turn
            // would never come.
            "speed" => s.speed = rating(v, &k, 1, u8::MAX)?,
            "strength" => s.strength = b(v)?,
            "constitution" => s.constitution = rating(v, &k, 1, CONSTITUTION_MAX)?,
            "life_force" | "life" => life_given = Some(rating(v, &k, 1, CONSTITUTION_MAX)?),
            "dexterity" => s.dexterity = b(v)?,
            "wisdom" => s.wisdom = b(v)?,
            "power" => s.power = Some(b(v)?),
            "size" => s.size = b(v)?,
            "dodge" => s.dodge = b(v)?,
            "parry" => s.parry = b(v)?,
            "armor_skill" => s.armor_skill = b(v)?,
            "melee" => s.melee = b(v)?,
            "missile" => s.missile = b(v)?,
            "magic_defense" => s.magic_defense = MagicDefense::from_code(rating(v, &k, 0, 3)?),
            // The most a player holds (inventory 1); more would be cut.
            "gold" => s.gold = ranged(v, "gold", 0, GOLD_LIMIT.into())? as u16,
            "possessions" => {
                s.possessions = v
                    .split(',')
                    .filter(|t| !t.trim().is_empty())
                    .map(|t| possession(adv, t.trim()))
                    .collect::<Result<_, _>>()?
            }
            _ => return Err(format!("unknown player key \"{k}\"")),
        }
    }
    // A sturdy character starts at its Constitution unless told otherwise.
    s.life_force = match life_given {
        Some(l) if l > s.constitution => {
            return Err(format!(
                "life_force {l} is more than the Constitution {}",
                s.constitution
            ));
        }
        Some(l) => l,
        None => s.constitution,
    };
    Ok((n - 1, s))
}

/// The options after a walking step's squares.
const AVOID_TAKES: &str = "avoid-takes";
const ENCOUNTER: &str = "encounter";

fn step(adv: &Adventure, w: &[String]) -> Result<Action, String> {
    let (verb, mut rest) = (w[0].to_ascii_lowercase(), &w[1..]);
    let mut avoid = false;
    let mut encounter = false;
    if matches!(verb.as_str(), "walk" | "door" | "goto" | "take" | "bump") {
        while let Some((last, head)) = rest.split_last() {
            if last.eq_ignore_ascii_case(AVOID_TAKES) && !avoid {
                avoid = true;
            } else if last.eq_ignore_ascii_case(ENCOUNTER) && !encounter && verb == "walk" {
                encounter = true;
            } else {
                break;
            }
            rest = head;
        }
    } else if rest.iter().any(|r| r.eq_ignore_ascii_case(AVOID_TAKES)) {
        return Err(format!("{AVOID_TAKES} goes with walk, door, goto, take and bump"));
    }
    if matches!(verb.as_str(), "door" | "goto" | "take" | "bump")
        && rest.iter().any(|r| r.eq_ignore_ascii_case(ENCOUNTER))
    {
        return Err(format!("{ENCOUNTER} goes with walk"));
    }
    Ok(match verb.as_str() {
        "as" => match rest {
            [s] if s.eq_ignore_ascii_case("both") => Action::As(Sel::Both),
            [n] => {
                let n: usize = num(n, "player")?;
                if !(1..=MAX_PLAYERS).contains(&n) {
                    return Err(format!("player {n} is not 1..={MAX_PLAYERS}"));
                }
                Action::As(Sel::One(n - 1))
            }
            _ => return Err("as 1|2|..|both".into()),
        },
        "walk" => {
            let (x, y) = xy(rest)?;
            Action::Walk {
                x,
                y,
                avoid,
                encounter,
            }
        }
        "door" => {
            let (x, y) = xy(rest)?;
            Action::Door(x, y, avoid)
        }
        "take" => {
            let (x, y) = xy(rest)?;
            Action::Take(x, y, avoid)
        }
        "bump" => {
            let (x, y) = xy(rest)?;
            Action::Bump(x, y, avoid)
        }
        "goto" => match rest {
            [r, m] => Action::Goto {
                region: num(r, "REGION")?,
                room: num(m, "ROOM")?,
                at: None,
                avoid,
            },
            [r, m, x, y] => Action::Goto {
                region: num(r, "REGION")?,
                room: num(m, "ROOM")?,
                at: Some((num(x, "X")?, num(y, "Y")?)),
                avoid,
            },
            _ => return Err("goto REGION ROOM [X Y] [avoid-takes]".into()),
        },
        "attack" => match rest {
            [x, y] => Action::Attack(num(x, "X")?, num(y, "Y")?, None),
            [x, y, n] => Action::Attack(num(x, "X")?, num(y, "Y")?, Some(num(n, "N")?)),
            _ => return Err("attack X Y [N]".into()),
        },
        "fire" => match rest {
            [x, y] => Action::Fire(num(x, "X")?, num(y, "Y")?, None),
            [x, y, n] => Action::Fire(num(x, "X")?, num(y, "Y")?, Some(num(n, "N")?)),
            _ => return Err("fire X Y [N]".into()),
        },
        "use" => {
            let (t, at) = thing_at(adv, rest)?;
            Action::Use(t, at)
        }
        "cast" => {
            let (t, at) = thing_at(adv, rest)?;
            Action::Cast(t, at)
        }
        "drop" => match rest.split_last() {
            Some((d, head)) if !head.is_empty() && dir(d).is_some() => {
                Action::Drop(thing(adv, head)?, dir(d))
            }
            _ => Action::Drop(thing(adv, rest)?, None),
        },
        "ready" => Action::Ready(thing(adv, rest)?),
        "buy" => Action::Buy(thing(adv, rest)?),
        "sell" => Action::Sell(thing(adv, rest)?),
        "wait" | "rest" => Action::Wait(count(rest)?),
        "idle" => Action::Idle(count(rest)?),
        "leave" | "save" | "restore" if !rest.is_empty() => {
            return Err(format!("{verb} takes nothing after it"));
        }
        "leave" => Action::Leave,
        "save" => Action::Save,
        "restore" => Action::Restore,
        "retire" => match rest {
            [s] if s.eq_ignore_ascii_case("save") => Action::Retire(true),
            [s] if s.eq_ignore_ascii_case("destroy") => Action::Retire(false),
            _ => return Err("retire save|destroy".into()),
        },
        "expect" => Action::Expect(expect(adv, rest)?),
        "player" => return Err("player lines go in the header, before the first step".into()),
        _ => return Err(format!("unknown step \"{}\"", w[0])),
    })
}

fn expect(adv: &Adventure, w: &[String]) -> Result<Expect, String> {
    let verb = w.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    let rest = w.get(1..).unwrap_or_default();
    if matches!(verb.as_str(), "alive" | "dead" | "won") && !rest.is_empty() {
        return Err(format!("expect {verb} takes nothing after it"));
    }
    Ok(match verb.as_str() {
        "at" => match rest {
            [r, m, x, y] => Expect::At(num(r, "REGION")?, num(m, "ROOM")?, num(x, "X")?, num(y, "Y")?),
            _ => return Err("expect at REGION ROOM X Y".into()),
        },
        "owns" => Expect::Owns(thing(adv, rest)?, true),
        "not" if rest.first().is_some_and(|s| s.eq_ignore_ascii_case("owns")) => {
            Expect::Owns(thing(adv, &rest[1..])?, false)
        }
        "message" => match rest {
            [n] => Expect::Message(num(n, "message number")?),
            _ => return Err("expect message N".into()),
        },
        "alive" if rest.is_empty() => Expect::Alive,
        "won" if rest.is_empty() => Expect::Won,
        "area" => match rest {
            [] => Expect::Area(None),
            [n] => {
                let n: u8 = num(n, "area")?;
                if !(1..=4).contains(&n) {
                    return Err(format!("area {n} is not 1..=4"));
                }
                Expect::Area(Some(n))
            }
            _ => return Err("expect area [N]".into()),
        },
        "dead" if rest.is_empty() => Expect::Dead,
        "life" => match rest {
            [op, n] => {
                let op = match op.as_str() {
                    ">=" => Cmp::Ge,
                    "<=" => Cmp::Le,
                    ">" => Cmp::Gt,
                    "<" => Cmp::Lt,
                    "=" | "==" => Cmp::Eq,
                    _ => return Err(format!("unknown comparison \"{op}\"")),
                };
                Expect::Life(op, num(n, "N")?)
            }
            _ => return Err("expect life >= N".into()),
        },
        _ => return Err("expect at|owns|not owns|message|alive|dead|won|life|area ...".into()),
    })
}

/// A script file's text: UTF-8 (a byte order mark first is fine).
/// UTF-16, which some editors save by default, is refused by name.
pub fn text(bytes: &[u8]) -> Result<String, String> {
    let utf16 = bytes.starts_with(&[0xFF, 0xFE])
        || bytes.starts_with(&[0xFE, 0xFF])
        || (bytes.len() >= 2 && (bytes[0] == 0 || bytes[1] == 0));
    if utf16 {
        return Err("the script looks like UTF-16 text; save it as UTF-8".into());
    }
    String::from_utf8(bytes.to_vec()).map_err(|e| format!("the script is not UTF-8 text ({e})"))
}

/// Parses a script for a game of at least `players` players (`--players`,
/// play.md 1); thing names are looked up in `adv`. An `as N` past the
/// game's players is refused here, not when the step comes.
pub fn parse(text: &str, adv: &Adventure, players: usize) -> Result<Script, String> {
    // The byte order mark some editors put first is not part of line 1.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut setups = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let body = strip_comment(raw).trim();
        if body.is_empty() {
            continue;
        }
        let err = |e: String| format!("line {line}: {e}: {body}");
        let w = words(body).map_err(err)?;
        if w[0].eq_ignore_ascii_case("player") {
            if !steps.is_empty() {
                return Err(err("player lines go in the header, before the first step".into()));
            }
            let (n, s) = setup(adv, &w[1..]).map_err(err)?;
            setups.retain(|(m, _)| *m != n);
            setups.push((n, s));
            continue;
        }
        let action = step(adv, &w).map_err(err)?;
        steps.push(Step {
            line,
            text: body.to_string(),
            action,
        });
    }
    let script = Script {
        players: setups,
        steps,
    };
    let count = script.count(players);
    for step in &script.steps {
        if let Action::As(Sel::One(p)) = step.action {
            if p >= count {
                return Err(format!(
                    "line {}: the game has {count} player{} (--players or the header's highest player N), \
                     so there is no player {}: {}",
                    step.line,
                    if count == 1 { "" } else { "s" },
                    p + 1,
                    step.text
                ));
            }
        }
    }
    Ok(script)
}
