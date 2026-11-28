// SPDX-License-Identifier: GPL-3.0-or-later

//! The `mem` experiment (docs/capture.md 10.12): from a snapshot just before
//! a roll, optionally with the random state set to the run's index, runs on
//! and logs every change of the watched bytes. The addresses come only from
//! the clean-room researcher (capture.md section 9); the outcome is then
//! checked against the reported rule with `scripts/linefit.py`.

use crate::experiment::{Runner, RANDOM_STATE, TURN_LIMIT};
use serde_json::json;

/// Instructions between looks at the watched bytes.
const LOOK: u64 = 20_000;
/// Instructions run on after the refill with `until_refill`.
const TAIL: u64 = 600_000;

/// Hex addresses, comma-separated (`F5A2,1CC9`).
pub fn parse_addrs(s: &str) -> Result<Vec<u16>, String> {
    s.split(',')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(|a| u16::from_str_radix(a.trim_start_matches('$'), 16).map_err(|_| format!("{a}: want hex")))
        .collect()
}

/// `ADDR=VALUE` (hex address, decimal value) for bytes set before the run.
pub fn parse_set(s: &str) -> Result<(u16, u8), String> {
    let (a, v) = s.split_once('=').ok_or(format!("{s}: want ADDR=VALUE"))?;
    let a = parse_addrs(a)?
        .first()
        .copied()
        .ok_or(format!("{s}: no address"))?;
    let v: u8 = v.parse().map_err(|_| format!("{s}: value 0..255"))?;
    Ok((a, v))
}

/// `DIR:N,DIR:N,..`: the stick held each way for N instructions (k and m
/// suffixes), one after another from the run's start; `none` lets go.
pub fn parse_push(s: &str) -> Result<Vec<(String, u64)>, String> {
    s.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (dir, n) = p.split_once(':').ok_or(format!("{p}: want DIR:N"))?;
            crate::script::joy_bits(dir).ok_or(format!("{dir}: not a direction"))?;
            let n = crate::script::parse_count(n).ok_or(format!("{n}: want a count"))?;
            Ok((dir.to_string(), n))
        })
        .collect()
}

/// What a `mem` run does (`mem_run`).
pub struct MemSetup {
    /// Bytes set before the run.
    pub sets: Vec<(u16, u8)>,
    /// Bytes watched.
    pub watch: Vec<u16>,
    /// Instructions to run.
    pub limit: u64,
    /// Stop shortly after the movement bar refills.
    pub until_refill: bool,
    /// Log every draw of the random state.
    pub draws: bool,
    /// Answer messages shown on a creature's turn (a creature picking up
    /// gold, 10.14.4) with the button: the players' names, so a mover not
    /// among them is a creature. Needs the glyph table.
    pub answer: Option<Vec<String>>,
    /// The stick from the run's start (`parse_push`), then let go.
    pub push: Vec<(String, u64)>,
    /// With `answer`: the death message (the one offering F1, 10.22) is
    /// answered with F1 instead of the button, whoever the strip names.
    pub death_f1: bool,
    /// Read the watched bytes from RAM (the `ram` bank), not as the CPU
    /// sees them: bytes under the ROMs otherwise read the ROM's byte
    /// whenever the program has it banked in (10.22).
    pub ram: bool,
    /// With `answer`: also answer with the button, whoever the strip
    /// names, any message holding one of these comma-separated words (the restore's "press button
    /// of the joystick" screens, 10.22).
    pub answer_text: Option<String>,
    /// Save a snapshot with disks at the run's end, `end{run}.vsf`.
    pub end_dump: bool,
}

/// Rows of the inner screen below the name strip, where messages show.
const MESSAGE_ROWS: std::ops::Range<usize> = 170..200;
/// Whether the message area holds any text: pixels other than black and
/// the area's most common colour (its background).
fn message_shown(f: &crate::screen::Frame) -> bool {
    let (_, _, w, h) = f.inner();
    let mut counts = [0usize; 256];
    for y in MESSAGE_ROWS.filter(|&y| y < h) {
        for x in 0..w {
            counts[f.at(x, y) as usize] += 1;
        }
    }
    // Black (the movement bar's column) doesn't count either.
    counts[0] = 0;
    let total: usize = counts.iter().sum();
    let bg = counts.iter().copied().max().unwrap_or(0);
    total - bg > 50
}

/// The message area read as text, in the message's own colour (the most
/// common colour below the name strip other than black and the
/// background), one string
/// per text line, blank lines dropped.
pub fn message_text(f: &crate::screen::Frame, t: &crate::glyphs::Table) -> Vec<String> {
    let (_, _, w, h) = f.inner();
    let mut counts = [0usize; 256];
    // Below the name strip (to 176), whose colour would otherwise win.
    for y in (176..MESSAGE_ROWS.end).filter(|&y| y < h) {
        for x in 0..w {
            counts[f.at(x, y) as usize] += 1;
        }
    }
    counts[0] = 0;
    let mut order: Vec<usize> = (0..256).filter(|&i| counts[i] > 0).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
    let Some(&ink) = order.get(1) else {
        return Vec::new();
    };
    let rgb = f.palette.get(ink).copied().unwrap_or([255, 0, 255]);
    let y0 = MESSAGE_ROWS.start.saturating_sub(8);
    let s = crate::glyphs::Screen::from_frame(f, &[rgb], &[]).rows(y0, MESSAGE_ROWS.end - y0);
    crate::glyphs::read(&s, t)
        .lines
        .into_iter()
        .filter(|l| !l.trim().is_empty())
        .collect()
}

/// Whether message lines are the death message: it offers F1.
pub fn is_death_message(lines: &[String]) -> bool {
    lines.iter().any(|l| l.contains("F1"))
}

impl Runner<'_> {
    /// One `mem` run: restore, set `sets` and (if `state`) the random state,
    /// then look every 20,000 instructions for `limit` instructions, or until
    /// 600,000 instructions after the movement bar refills (`until_refill`:
    /// the top of the next turn), logging each watched byte's changes.
    pub fn mem_run(&mut self, run: usize, state: Option<u8>, setup: &MemSetup) -> Result<(), String> {
        let MemSetup {
            sets,
            watch,
            limit,
            until_refill,
            draws,
            answer,
            push,
            death_f1,
            ram,
            answer_text,
            end_dump,
        } = setup;
        let (sets, watch, limit, until_refill, draws) =
            (&sets[..], &watch[..], *limit, *until_refill, *draws);
        self.reset(0)?;
        // With `draws`, every store to the random state stops the machine:
        // the new state (the draw's raw number) and the raster line are
        // logged, so each roll can be checked on its own (10.14).
        let lin = if draws {
            let names = self.s.vice.mon.registers_available().map_err(|e| e.to_string())?;
            names.iter().find(|(_, n)| n == "LIN").map(|(i, _)| *i)
        } else {
            None
        };
        let checkpoint = if draws {
            Some(
                self.s
                    .vice
                    .mon
                    .watch_store(RANDOM_STATE)
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        let mut draw_log = Vec::new();
        let mut answered = Vec::new();
        let mut pressed = false;
        // When F1 was last fed: fed again only if the message is still up
        // 2 million instructions later (a fed key is sometimes dropped).
        let mut fed: Option<u64> = None;
        for &(a, v) in sets {
            self.s.vice.mon.mem_set(a, &[v]).map_err(|e| e.to_string())?;
        }
        if let Some(s) = state {
            self.s
                .vice
                .mon
                .mem_set(RANDOM_STATE, &[s])
                .map_err(|e| e.to_string())?;
        }
        let bank = if *ram {
            let banks = self.s.vice.mon.banks_available().map_err(|e| e.to_string())?;
            Some(
                banks
                    .iter()
                    .find(|(_, n)| n == "ram")
                    .map(|(i, _)| *i)
                    .ok_or(format!("no ram bank in {banks:?}"))?,
            )
        } else {
            None
        };
        let read = |r: &mut Self| -> Result<Vec<u8>, String> {
            watch
                .iter()
                .map(|&a| {
                    match bank {
                        Some(b) => r.s.vice.mon.mem_read_bank(a, a, b),
                        None => r.s.vice.mon.mem_read(a, a, false),
                    }
                    .map_err(|e| e.to_string())
                    .map(|b| b.first().copied().unwrap_or(0))
                })
                .collect()
        };
        let start = read(self)?;
        let mut last = start.clone();
        let mut changes = Vec::new();
        let mut bar = self.look()?.bar;
        let (mut t, mut refilled) = (0u64, None);
        // Chunks a checkpoint cut short (each a draw).
        let mut cut = 0u64;
        // The stick schedule: (direction, the time it ends).
        let mut schedule = Vec::new();
        let mut end = 0u64;
        for (dir, n) in push {
            end += n;
            schedule.push((dir.as_str(), end));
        }
        let mut held: Option<&str> = None;
        let mut limit = if until_refill {
            limit.max(TURN_LIMIT)
        } else {
            limit
        };
        while t < limit {
            if !schedule.is_empty() {
                let want = schedule.iter().find(|&&(_, e)| t < e).map_or("none", |&(d, _)| d);
                if held != Some(want) {
                    self.joy(want)?;
                    held = Some(want);
                }
            }
            if checkpoint.is_some() {
                // Chunks short enough that a hit ends one early, then read.
                // A cut chunk still counts its whole 2,000 in `t` (VICE
                // doesn't say how far it got): `t` is the instructions
                // asked for, and runs ahead of those run by under 2,000 a
                // cut chunk (`cut`; docs/capture.md 10.14).
                let mut done = 0;
                while done < LOOK {
                    let hit = self.s.run_to_checkpoint(2_000).map_err(|e| e.to_string())?;
                    done += 2_000;
                    if hit {
                        cut += 1;
                        let raw = self
                            .s
                            .vice
                            .mon
                            .mem_read(RANDOM_STATE, RANDOM_STATE, false)
                            .map_err(|e| e.to_string())?;
                        let line = match lin {
                            Some(id) => self
                                .s
                                .vice
                                .mon
                                .registers()
                                .map_err(|e| e.to_string())?
                                .iter()
                                .find(|(i, _)| *i == id)
                                .map(|(_, v)| *v),
                            None => None,
                        };
                        draw_log.push(json!({"t": t + done, "raw": raw.first(), "line": line}));
                    }
                }
            } else {
                self.step(LOOK)?;
            }
            t += LOOK;
            let now = read(self)?;
            for (i, (&a, &b)) in last.iter().zip(&now).enumerate() {
                if a != b {
                    changes.push(json!({"t": t, "addr": format!("{:04X}", watch[i]), "from": a, "to": b}));
                }
            }
            last = now;
            if let Some(players) = answer {
                if pressed {
                    self.joy("none")?;
                    pressed = false;
                } else {
                    let f = self.s.frame().map_err(|e| e.to_string())?;
                    let t_ = self
                        .glyphs
                        .as_ref()
                        .ok_or("no glyph table (--glyphs or ACSVM_CAPTURE_GLYPHS)")?;
                    let (mover, _) = crate::turns::strip(&f, t_);
                    let shown = message_shown(&f);
                    let death = *death_f1
                        && shown
                        && fed.is_none_or(|w| t >= w + 2_000_000)
                        && is_death_message(&message_text(&f, t_));
                    let waiting = *death_f1 && fed.is_some_and(|w| t < w + 2_000_000);
                    let text_hit = !death
                        && shown
                        && answer_text.as_ref().is_some_and(|w| {
                            let lines = message_text(&f, t_);
                            w.split(',').any(|w| lines.iter().any(|l| l.contains(w)))
                        });
                    if death
                        || (!waiting
                            && (text_hit || (!mover.is_empty() && !players.contains(&mover) && shown)))
                    {
                        if answered.len() < 16 {
                            let png = self
                                .s
                                .out
                                .join(format!("answer{run}-{:02}.png", answered.len() + 1));
                            f.save_png(&png, false, 2).map_err(|e| e.to_string())?;
                        }
                        if death {
                            // F1 goes on from here; the next look waits
                            // for the message to go (no stick to let go).
                            self.s
                                .vice
                                .mon
                                .keyboard_feed(&crate::script::petscii("{F1}"))
                                .map_err(|e| e.to_string())?;
                            fed = Some(t);
                        } else {
                            self.joy("fire")?;
                            pressed = true;
                        }
                        answered.push(json!({"t": t, "mover": mover, "f1": death}));
                    }
                }
            }
            let b = self.look()?.bar;
            if b > bar + 4 && refilled.is_none() {
                refilled = Some(t);
                if until_refill {
                    // A little longer: the top-of-turn draws come just after
                    // the refill, the next idle move's much later.
                    limit = t + TAIL;
                }
            }
            bar = b;
        }
        if answer.is_some() {
            let f = self.s.frame().map_err(|e| e.to_string())?;
            f.save_png(&self.s.out.join(format!("end{run}.png")), false, 2)
                .map_err(|e| e.to_string())?;
        }
        if let Some(n) = checkpoint {
            self.s.vice.mon.delete_checkpoint(n).map_err(|e| e.to_string())?;
        }
        if *end_dump {
            let p = self.s.out.join(format!("end{run}.vsf"));
            self.s
                .vice
                .mon
                .dump(&p.display().to_string(), true)
                .map_err(|e| e.to_string())?;
        }
        let names: Vec<String> = watch.iter().map(|a| format!("{a:04X}")).collect();
        self.write(json!({
            "kind": "mem", "run": run, "state": state, "watch": names, "start": start,
            "end": last, "changes": changes, "draws": draw_log, "answered": answered, "refilled_at": refilled, "ran": t, "cut": cut,
            "push": push.iter().map(|(d, n)| format!("{d}:{n}")).collect::<Vec<_>>(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_sets() {
        assert_eq!(parse_addrs("F5A2, $1CC9").unwrap(), vec![0xF5A2, 0x1CC9]);
        assert!(parse_addrs("G1").is_err());
        assert_eq!(parse_set("F65F=0").unwrap(), (0xF65F, 0));
        assert!(parse_set("F65F").is_err());
        assert_eq!(
            parse_push("e:300k, none:1m").unwrap(),
            vec![("e".into(), 300_000), ("none".into(), 1_000_000)]
        );
        assert!(parse_push("up").is_err());
    }

    #[test]
    fn death_message() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(is_death_message(&l(&[
            "PRESS BUTTON TO RESTORE",
            "PRESS F1 TO GO ON"
        ])));
        assert!(!is_death_message(&l(&["EE HARMS", "T WITH"])));
        assert!(!is_death_message(&[]));
    }
}
