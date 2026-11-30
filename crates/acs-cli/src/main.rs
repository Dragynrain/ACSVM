// SPDX-License-Identifier: GPL-3.0-or-later

//! `acs`: the adventure inspector, and `acs play`, a scripted playthrough.

mod play;
mod script;

// acs-core's fixture builder for the play tests (as acs-engine's unit tests).
#[cfg(test)]
mod play_tests;
#[cfg(test)]
#[path = "../../acs-core/tests/common/mod.rs"]
mod test_fixture;

use acs_core::model::{Adventure, Destination, ThingKind};
use acs_core::{decode, Decoded, Image, Platform, Severity};
use clap::{Parser, Subcommand, ValueEnum};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "acs", version, about = env!("CARGO_PKG_DESCRIPTION"))]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum PlatformArg {
    Pc,
    C64,
    Amiga,
}

#[derive(Subcommand)]
enum Command {
    /// Print a summary of an adventure and write it as JSON.
    Dump {
        /// Adventure file: .d64 (C64), ADVEN.FPY / ADVEN.HRD (PC), `adventure`
        /// or an .adf disk (Amiga), or an .advx bundle.
        file: PathBuf,
        /// JSON output path (default: <file stem>.acs.json next to the input; "-" for stdout).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Override platform detection.
        #[arg(long, value_enum)]
        platform: Option<PlatformArg>,
        /// Print every region, room, thing and creature, not just counts.
        #[arg(short, long)]
        verbose: bool,
    },
    /// Write every picture as a PNG (C64 pixels shown double wide).
    Pictures {
        file: PathBuf,
        outdir: PathBuf,
        /// Integer upscale factor, 1 to 64.
        #[arg(short, long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=64))]
        scale: u32,
        #[arg(long, value_enum)]
        platform: Option<PlatformArg>,
        /// Also write a contact sheet of all pictures (sheet.png).
        #[arg(long)]
        sheet: bool,
    },
    /// Write an Extended bundle (.advx) from model JSON (docs/content.md 2).
    /// For a model JSON that is already Extended; adventures build with `acs build`.
    Bundle {
        /// The model, as `dump` writes it.
        model: PathBuf,
        /// The bundle to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Licence named in the manifest.
        #[arg(long, default_value = "CC BY-SA 4.0")]
        license: String,
        /// Native HD art: an atlas whose place N is picture N.
        #[arg(long)]
        art: Option<PathBuf>,
        /// The atlas's tile size in pixels.
        #[arg(long, default_value_t = 64)]
        tile: u32,
    },
    /// Build an adventure's source folder into a bundle (docs/content.md 3).
    Build {
        /// The source folder (adventure.toml, things.toml, ...).
        dir: PathBuf,
        /// The bundle to write.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Remake an original adventure as a bundle, its stock pictures, names
    /// and ratings swapped for a kit's (docs/sharing.md 5.1).
    Remake {
        /// The original adventure, as for dump (not a bundle).
        file: PathBuf,
        /// The map: which pictures are stock and what replaces them.
        map: PathBuf,
        /// The kit folder (kit.toml, atlas, things, creatures).
        #[arg(long)]
        kit: PathBuf,
        /// The bundle to write.
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, value_enum)]
        platform: Option<PlatformArg>,
    },
    /// Copy the adventure file off an Amiga .adf disk, checking it decodes.
    Extract {
        /// The .adf disk image.
        disk: PathBuf,
        /// Where to write it (default: `adventure` in a folder named after
        /// the disk, next to it, where the corpus tests find it).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Play an adventure with a scripted walkthrough (docs/play.md).
    Play {
        /// Adventure file, as for dump.
        file: PathBuf,
        /// The walkthrough script.
        #[arg(long)]
        script: PathBuf,
        /// The game's seed.
        #[arg(long)]
        seed: u64,
        /// Players in the game, 1 to 4 (at least those the script's header names).
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=4))]
        players: u8,
        /// Save file written at the end (also after a failure).
        #[arg(long)]
        save: PathBuf,
        /// Trace: each step, its commands and their events, one JSON a line.
        #[arg(long)]
        trace: Option<PathBuf>,
        #[arg(long, value_enum)]
        platform: Option<PlatformArg>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("acs: {e}");
            ExitCode::FAILURE
        }
    }
}

type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;

/// The exit code when the decoder hit data it could not interpret (clap
/// takes 2 for a usage error; usage.md).
const DECODER_ERRORS: u8 = 3;

/// An error about `path`, named first.
fn about(path: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", path.display())
}

fn read(path: &Path) -> AnyResult<Vec<u8>> {
    Ok(std::fs::read(path).map_err(|e| about(path, e))?)
}

fn write(path: &Path, bytes: &[u8]) -> AnyResult<()> {
    Ok(std::fs::write(path, bytes).map_err(|e| about(path, e))?)
}

fn create(path: &Path) -> AnyResult<File> {
    Ok(File::create(path).map_err(|e| about(path, e))?)
}

fn create_dir(path: &Path) -> AnyResult<()> {
    Ok(std::fs::create_dir_all(path).map_err(|e| about(path, e))?)
}

/// `path` made absolute: canonical when it exists, else its folder's
/// canonical path and its name.
fn resolved(path: &Path) -> PathBuf {
    if let Ok(c) = path.canonicalize() {
        return c;
    }
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    match (dir.canonicalize(), path.file_name()) {
        (Ok(d), Some(n)) => d.join(n),
        _ => std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
    }
}

/// Whether two paths name the same file (Windows names ignore case).
fn same_file(a: &Path, b: &Path) -> bool {
    let (a, b) = (resolved(a), resolved(b));
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Refuses an output that is one of the inputs or another output, so a
/// typo can't overwrite the adventure or the script.
fn distinct(inputs: &[(&str, &Path)], outputs: &[(&str, &Path)]) -> AnyResult<()> {
    for (i, (what, out)) in outputs.iter().enumerate() {
        let others = inputs.iter().chain(&outputs[..i]);
        if let Some((other, _)) = others.into_iter().find(|(_, p)| same_file(out, p)) {
            return Err(format!("{what} {} is the same file as the {other}", out.display()).into());
        }
    }
    Ok(())
}

fn load(file: &Path, platform: Option<PlatformArg>) -> AnyResult<Decoded> {
    let name = file.to_string_lossy();
    // By extension or zip signature, as the viewer does.
    let head = {
        use std::io::Read;
        let mut b = [0u8; 4];
        let n = File::open(file)
            .and_then(|mut f| f.read(&mut b))
            .map_err(|e| about(file, e))?;
        b[..n].to_vec()
    };
    if acs_bundle::is_bundle(&name, &head) {
        let bundle = acs_bundle::read(&read(file)?).map_err(|e| about(file, e))?;
        return Ok(Decoded {
            adventure: bundle.adventure,
            diagnostics: Vec::new(),
        });
    }
    let platform = platform.map(|p| match p {
        PlatformArg::Pc => Platform::Pc,
        PlatformArg::C64 => Platform::C64,
        PlatformArg::Amiga => Platform::Amiga,
    });
    let image = Image::open(file, platform).map_err(|e| about(file, e))?;
    let decoded = decode(&image).map_err(|e| about(file, e))?;
    for d in &decoded.diagnostics {
        eprintln!("{d}");
    }
    Ok(decoded)
}

/// The adventure file on an Amiga disk image, and what it decodes to: a
/// file that doesn't decode is refused rather than written.
fn extract(disk: &[u8]) -> AnyResult<(Vec<u8>, Adventure)> {
    if !acs_core::adf::is_adf(disk) {
        return Err("not an Amiga .adf disk image".into());
    }
    let bytes = acs_core::adf::adventure(disk)?;
    let decoded = decode(&Image::from_bytes(Platform::Amiga, bytes.clone())?)?;
    if let Some(e) = decoded.errors().next() {
        return Err(format!("the adventure on this disk doesn't decode cleanly: {e}").into());
    }
    Ok((bytes, decoded.adventure))
}

/// Where `extract` writes by default: `adventure` in a folder named after
/// the disk, next to it (`DISK.adf` gives `DISK/adventure`). A disk with
/// no extension would name its own file as the folder, so its folder is
/// `DISK.d`.
fn extract_default(disk: &Path) -> PathBuf {
    let stem = disk.file_stem().unwrap_or_default().to_string_lossy();
    let dir = if disk.extension().is_some() {
        stem.into_owned()
    } else {
        format!("{stem}.d")
    };
    disk.with_file_name(dir).join("adventure")
}

/// `acs play`'s lines as they come: progress on stdout, the trace to its
/// file (play.md 4). A trace write that fails stops the trace, and the
/// error is reported at the end.
struct CliSink {
    trace: Option<(PathBuf, BufWriter<File>)>,
    error: Option<String>,
}

impl CliSink {
    /// Flushes the trace; the first error it met, naming the file.
    fn finish(&mut self) -> Result<(), String> {
        if let Some((path, w)) = &mut self.trace {
            if let Err(e) = w.flush() {
                self.error.get_or_insert(about(path, e));
            }
        }
        self.trace = None;
        self.error.take().map_or(Ok(()), Err)
    }
}

impl play::Sink for CliSink {
    fn progress(&mut self, line: &str) {
        println!("{line}");
    }

    fn trace(&mut self, line: &str) {
        if let Some((path, w)) = &mut self.trace {
            if let Err(e) = writeln!(w, "{line}") {
                self.error = Some(about(path, e));
                self.trace = None;
            }
        }
    }

    fn flush(&mut self) {
        if let Some((path, w)) = &mut self.trace {
            if let Err(e) = w.flush() {
                self.error = Some(about(path, e));
                self.trace = None;
            }
        }
    }
}

fn run(cli: Cli) -> AnyResult<ExitCode> {
    match cli.command {
        Command::Dump {
            file,
            output,
            platform,
            verbose,
        } => {
            let out = output.unwrap_or_else(|| {
                let stem = file.file_stem().unwrap_or_default().to_string_lossy();
                file.with_file_name(format!("{stem}.acs.json"))
            });
            let to_stdout = out.as_os_str() == "-";
            if !to_stdout {
                distinct(&[("adventure", &file)], &[("output", &out)])?;
            }
            let decoded = load(&file, platform)?;
            let text = summary(&decoded.adventure, verbose);
            if to_stdout {
                // stdout holds the JSON alone, so the summary goes to stderr.
                eprint!("{text}");
                let mut w = std::io::stdout().lock();
                serde_json::to_writer_pretty(&mut w, &decoded.adventure)?;
                writeln!(w)?;
                w.flush()?;
            } else {
                print!("{text}");
                let mut w = BufWriter::new(create(&out)?);
                serde_json::to_writer_pretty(&mut w, &decoded.adventure).map_err(|e| about(&out, e))?;
                w.flush().map_err(|e| about(&out, e))?;
                eprintln!("wrote {}", out.display());
            }
            Ok(exit_for(&decoded))
        }
        Command::Pictures {
            file,
            outdir,
            scale,
            platform,
            sheet,
        } => {
            let decoded = load(&file, platform)?;
            let adv = &decoded.adventure;
            let scale = scale.max(1);
            let sheet_path = outdir.join("sheet.png");
            let names: Vec<PathBuf> = (0..adv.pictures.len())
                .map(|n| outdir.join(format!("picture-{n:03}.png")))
                .collect();
            let outs: Vec<(&str, &Path)> = names
                .iter()
                .map(|p| ("picture", p.as_path()))
                .chain(sheet.then_some(("sheet", sheet_path.as_path())))
                .collect();
            for (what, out) in &outs {
                distinct(&[("adventure", &file)], &[(what, out)])?;
            }
            // Refuse a sheet too big to make before writing anything.
            let layout = if sheet {
                Some(sheet_layout(adv, scale)?)
            } else {
                None
            };
            create_dir(&outdir)?;
            for (pic, path) in adv.pictures.iter().zip(&names) {
                let (w, h) = pic.display_size();
                let (sw, sh) = scaled(w, h, scale)?;
                let rgba = upscale(&pic.to_rgba(&adv.palette), w, h, scale);
                write_png(path, sw, sh, &rgba)?;
            }
            if let Some(layout) = layout {
                write_sheet(adv, &sheet_path, scale, layout)?;
            }
            println!("wrote {} pictures to {}", adv.pictures.len(), outdir.display());
            Ok(exit_for(&decoded))
        }
        Command::Bundle {
            model,
            output,
            license,
            art,
            tile,
        } => {
            let mut inputs = vec![("model", model.as_path())];
            if let Some(a) = &art {
                inputs.push(("atlas", a.as_path()));
            }
            distinct(&inputs, &[("output", &output)])?;
            let adventure: Adventure =
                serde_json::from_slice(&read(&model)?).map_err(|e| about(&model, e))?;
            let art = match art {
                Some(path) => Some(read_atlas(&path, tile, adventure.pictures.len())?),
                None => None,
            };
            let bundle = acs_bundle::Bundle {
                manifest: acs_bundle::Manifest::new(&adventure, &license),
                adventure,
                art,
            };
            let bytes = acs_bundle::write(&bundle)?;
            // Read it back: the same checks any player's copy gets.
            acs_bundle::read(&bytes)?;
            write(&output, &bytes)?;
            eprintln!("wrote {}", output.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Extract { disk, output } => {
            let out = output.unwrap_or_else(|| extract_default(&disk));
            distinct(&[("disk", &disk)], &[("output", &out)])?;
            let (bytes, adventure) = extract(&read(&disk)?).map_err(|e| about(&disk, e))?;
            if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
                create_dir(dir)?;
            }
            write(&out, &bytes)?;
            eprintln!(
                "wrote {}: {} ({} bytes)",
                out.display(),
                adventure.name.trim(),
                bytes.len()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Remake {
            file,
            map,
            kit,
            output,
            platform,
        } => {
            distinct(&[("adventure", &file), ("map", &map)], &[("output", &output)])?;
            let adventure = load(&file, platform)?.adventure;
            let map_text = String::from_utf8(read(&map)?).map_err(|e| about(&map, e))?;
            let kit = acs_build::Folder::read(&kit)?;
            let (bundle, report) = match acs_build::remake::remake(&adventure, &map_text, &kit) {
                Ok(b) => b,
                Err(problems) => {
                    for p in &problems {
                        eprintln!("{p}");
                    }
                    return Err(format!("{} problems; nothing written", problems.len()).into());
                }
            };
            let bytes = acs_bundle::write(&bundle)?;
            acs_bundle::read(&bytes)?;
            write(&output, &bytes)?;
            eprintln!(
                "wrote {}: {} stock pictures replaced, {} dropped, {} own kept, {} things and {} creatures renamed",
                output.display(),
                report.pictures,
                report.dropped,
                report.own,
                report.things,
                report.creatures
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Build { dir, output } => {
            distinct(&[("source folder", &dir)], &[("output", &output)])?;
            let folder = acs_build::Folder::read(&dir)?;
            let bundle = match acs_build::build(&folder) {
                Ok(b) => b,
                Err(problems) => {
                    for p in &problems {
                        eprintln!("{p}");
                    }
                    return Err(format!("{} problems; nothing written", problems.len()).into());
                }
            };
            let bytes = acs_bundle::write(&bundle)?;
            acs_bundle::read(&bytes)?;
            write(&output, &bytes)?;
            let a = &bundle.adventure;
            eprintln!(
                "wrote {}: {} regions, {} things, {} creatures, {} pictures",
                output.display(),
                a.regions.len(),
                a.things
                    .iter()
                    .filter(|t| !matches!(t.kind, ThingKind::Undefined))
                    .count(),
                a.creatures.len(),
                a.pictures.len()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Play {
            file,
            script,
            seed,
            players,
            save,
            trace,
            platform,
        } => {
            let mut outputs = vec![("--save", save.as_path())];
            if let Some(t) = &trace {
                outputs.push(("--trace", t.as_path()));
            }
            distinct(&[("adventure", &file), ("script", &script)], &outputs)?;
            let decoded = load(&file, platform)?;
            let text = script::text(&read(&script)?).map_err(|e| about(&script, e))?;
            let parsed =
                script::parse(&text, &decoded.adventure, players.into()).map_err(|e| about(&script, e))?;
            // Both outputs are made before playing: a bad path shows now,
            // not after the whole playthrough.
            let mut save_file = create(&save)?;
            let mut sink = CliSink {
                trace: match &trace {
                    Some(t) => Some((t.clone(), BufWriter::new(create(t)?))),
                    None => None,
                },
                error: None,
            };
            let out = play::play_to(&decoded.adventure, &parsed, seed, players.into(), &mut sink);
            // The trace is written as it goes; the save at the end. Each
            // is written whatever became of the other.
            let traced = sink.finish();
            if traced.is_ok() {
                if let Some(t) = &trace {
                    eprintln!("wrote {}", t.display());
                }
            }
            let saved = save_file
                .write_all(out.save.to_json().as_bytes())
                .and_then(|()| save_file.flush())
                .map_err(|e| about(&save, e));
            if saved.is_ok() {
                eprintln!("wrote {}", save.display());
            }
            let p = out.game.players();
            eprintln!(
                "{} commands played, round {}, {} of {} players alive",
                out.game.log().len(),
                out.game.round(),
                p.iter().filter(|p| p.alive).count(),
                p.len()
            );
            if let Some(f) = &out.failure {
                eprintln!("{f}");
            }
            let trace_failed = traced.is_err();
            if let Err(e) = traced {
                eprintln!("acs: {e}");
            }
            saved?;
            if out.failure.is_some() || trace_failed {
                return Ok(ExitCode::FAILURE);
            }
            Ok(exit_for(&decoded))
        }
    }
}

fn exit_for(d: &Decoded) -> ExitCode {
    if d.diagnostics.iter().any(|x| x.severity == Severity::Error) {
        ExitCode::from(DECODER_ERRORS)
    } else {
        ExitCode::SUCCESS
    }
}

/// A `w` x `h` RGBA image's size, refused past the most a PNG may decode
/// to ([`acs_bundle::DECODED_MAX`], as everywhere PNGs are read).
fn png_size(w: u64, h: u64) -> AnyResult<(u32, u32)> {
    let bytes = w.checked_mul(h).and_then(|n| n.checked_mul(4));
    match (bytes, u32::try_from(w), u32::try_from(h)) {
        (Some(b), Ok(w), Ok(h)) if b <= acs_bundle::DECODED_MAX => Ok((w, h)),
        _ => Err(format!(
            "a {w} x {h} picture is past the {} MiB a PNG may decode to; use a smaller --scale",
            acs_bundle::DECODED_MAX >> 20
        )
        .into()),
    }
}

/// A picture's size at `scale`.
fn scaled(w: u32, h: u32, scale: u32) -> AnyResult<(u32, u32)> {
    png_size(u64::from(w) * u64::from(scale), u64::from(h) * u64::from(scale))
}

fn upscale(rgba: &[u8], w: u32, h: u32, s: u32) -> Vec<u8> {
    if s == 1 {
        return rgba.to_vec();
    }
    let (w, h, s) = (w as usize, h as usize, s as usize);
    let mut out = Vec::with_capacity(w * h * s * s * 4);
    for y in 0..h {
        let row: Vec<u8> = (0..w)
            .flat_map(|x| {
                let i = (y * w + x) * 4;
                std::iter::repeat_n(&rgba[i..i + 4], s).flatten().copied()
            })
            .collect();
        for _ in 0..s {
            out.extend_from_slice(&row);
        }
    }
    out
}

/// Encodes in memory, then writes: every encoder and file error is
/// checked and names the file.
fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> AnyResult<()> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| about(path, e))?;
        writer.write_image_data(rgba).map_err(|e| about(path, e))?;
        writer.finish().map_err(|e| about(path, e))?;
    }
    write(path, &bytes)
}

/// The contact sheet's cell and whole size, checked before anything is
/// written.
#[derive(Clone, Copy)]
struct SheetLayout {
    cell: (u32, u32),
    size: (u32, u32),
}

const SHEET_COLS: u64 = 16;

fn sheet_layout(adv: &Adventure, scale: u32) -> AnyResult<SheetLayout> {
    // Each cell fits the largest picture; a bundle's need not match.
    let (tw, th) = adv
        .pictures
        .iter()
        .map(|p| p.display_size())
        .fold((1, 1), |(w, h), (pw, ph)| (w.max(pw), h.max(ph)));
    let (tw, th) = scaled(tw, th, scale)?;
    let rows = (adv.pictures.len() as u64).div_ceil(SHEET_COLS);
    let w = SHEET_COLS * (u64::from(tw) + 1) + 1;
    let h = rows * (u64::from(th) + 1) + 1;
    Ok(SheetLayout {
        cell: (tw, th),
        size: png_size(w, h)?,
    })
}

/// All pictures on one sheet, 16 per row, with a 1-pixel grey grid.
fn write_sheet(adv: &Adventure, path: &Path, scale: u32, layout: SheetLayout) -> AnyResult<()> {
    let cols = SHEET_COLS as usize;
    let (tw, th) = (layout.cell.0 as usize, layout.cell.1 as usize);
    let (w, h) = (layout.size.0 as usize, layout.size.1 as usize);
    let mut img = vec![0x80u8; w * h * 4];
    for (n, pic) in adv.pictures.iter().enumerate() {
        let (pw, ph) = pic.display_size();
        let tile = upscale(&pic.to_rgba(&adv.palette), pw, ph, scale);
        let (pw, ph) = (pw as usize * scale as usize, ph as usize * scale as usize);
        let (ox, oy) = ((n % cols) * (tw + 1) + 1, (n / cols) * (th + 1) + 1);
        for y in 0..ph {
            let src = y * pw * 4;
            let dst = ((oy + y) * w + ox) * 4;
            img[dst..dst + pw * 4].copy_from_slice(&tile[src..src + pw * 4]);
        }
    }
    write_png(path, layout.size.0, layout.size.1, &img)
}

/// The summary `dump` prints: on stdout, or on stderr when the JSON goes
/// to stdout.
fn summary(a: &Adventure, verbose: bool) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    // Writing to a String can't fail.
    macro_rules! out {
        () => {
            s.push('\n')
        };
        ($($t:tt)*) => {{
            let _ = writeln!(s, $($t)*);
        }};
    }
    out!("{} ({})", a.name, a.platform);
    out!("by {}", a.byline);
    out!();
    for line in a.intro.lines() {
        out!("  {line}");
    }
    out!();
    let palette: Vec<&str> = a.palette.colors.iter().map(|c| c.name.as_str()).collect();
    out!("palette: {}", palette.join(", "));
    out!("theme: {:?} (music {})", a.theme, a.theme.music_number());

    let things: Vec<_> = a
        .things
        .iter()
        .filter(|t| !matches!(t.kind, ThingKind::Undefined))
        .collect();
    let creatures: Vec<_> = a.creatures.iter().filter(|c| c.in_use).collect();
    let rooms: usize = a
        .regions
        .iter()
        .map(|r| r.rooms.iter().filter(|r| !r.deleted).count())
        .sum();
    let items: usize = a
        .regions
        .iter()
        .flat_map(|r| &r.rooms)
        .map(|r| r.items.len())
        .sum();
    out!(
        "{} regions, {rooms} rooms, {items} room items, {} things, {} creatures, {} pictures",
        a.regions.len(),
        things.len(),
        creatures.len(),
        a.pictures.len()
    );
    out!(
        "world map {:?}: start {},{}, {} doors, wrap {}",
        a.world.name,
        a.world.start.x,
        a.world.start.y,
        a.world.doors.len(),
        if a.world.wraps { "on" } else { "off" }
    );
    out!(
        "players: {}, retired: {}",
        a.players.len(),
        a.retired_players.len()
    );

    if !verbose {
        return s;
    }
    out!("\nregions:");
    for r in &a.regions {
        out!("  {:2} {}", r.number, r.name);
        for room in r.rooms.iter().filter(|r| !r.deleted) {
            let doors = room
                .items
                .iter()
                .filter_map(|i| i.destination)
                .map(|d| match d {
                    Destination::WorldMap { x, y } => format!("map {x},{y}"),
                    Destination::Room { region, room, .. } => format!("r{region}/{room}"),
                })
                .collect::<Vec<_>>();
            out!(
                "      {:2} {:15} {:2}x{:<2} items {:2}{}",
                room.number,
                room.name,
                room.width,
                room.height,
                room.items.len(),
                if doors.is_empty() {
                    String::new()
                } else {
                    format!("  doors: {}", doors.join(" "))
                }
            );
        }
    }
    out!("\nthings:");
    for t in &things {
        out!("  {:3} {:15} {}", t.number, t.name, t.kind.type_name());
    }
    out!("\ncreatures:");
    for c in &creatures {
        let class = c
            .class
            .and_then(|k| a.creature_classes.get(k as usize))
            .map(String::as_str)
            .unwrap_or("");
        out!(
            "  {:3} {:15} {:15} {:?} {} {}  CON {:2} STR {:2} DEX {:2} SPD {:2} WIS {:2} POW {:3}",
            c.number,
            c.name,
            class,
            c.strategy.alignment,
            if c.strategy.aggressive {
                "aggressive"
            } else {
                "peaceful"
            },
            if c.strategy.brave { "brave" } else { "cautious" },
            c.constitution,
            c.strength,
            c.dexterity,
            c.speed,
            c.wisdom,
            c.power
        );
    }
    s
}

/// An RGBA atlas for `acs bundle --art`: place N holds picture N, for every
/// place up to the adventure's picture count.
fn read_atlas(path: &Path, tile: u32, pictures: usize) -> AnyResult<acs_bundle::Art> {
    let file = File::open(path).map_err(|e| about(path, e))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| about(path, e))?;
    acs_bundle::png_fits(reader.info()).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).map_err(|e| about(path, e))?;
    if frame.color_type != png::ColorType::Rgba {
        return Err(format!(
            "{}: colour type {:?}, need RGBA",
            path.display(),
            frame.color_type
        )
        .into());
    }
    if !(16..=512).contains(&tile) {
        return Err(format!("--tile {tile} is outside 16 to 512").into());
    }
    if frame.width % tile != 0 || frame.height % tile != 0 {
        return Err(format!(
            "tile {tile} doesn't divide the {} x {} atlas",
            frame.width, frame.height
        )
        .into());
    }
    let places = (frame.width / tile) * (frame.height / tile);
    buf.truncate(frame.buffer_size());
    Ok(acs_bundle::Art {
        tile,
        width: frame.width,
        height: frame.height,
        rgba: buf,
        places: (0..places.min(pictures as u32)).map(|n| (n as u16, n)).collect(),
    })
}

#[cfg(test)]
mod extract_tests {
    use super::*;

    #[test]
    fn extract_takes_the_adventure_off_a_disk() {
        let mut f = test_fixture::Fixture::new(Platform::Amiga);
        f.header("DISK QUEST", "BY NOBODY", "HELLO");
        let file = f.build().data;
        for ffs in [false, true] {
            let disk = acs_core::adf::write_test_disk(&[("readme", b"x"), ("Adventure", &file)], ffs);
            let (bytes, adv) = extract(&disk).unwrap();
            assert_eq!(bytes, file);
            assert_eq!(adv.name.trim(), "DISK QUEST");
        }
        let empty = acs_core::adf::write_test_disk(&[("readme", b"x")], false);
        assert!(extract(&empty).is_err());
        assert!(extract(&file).is_err(), "a bare adventure file is not a disk");
    }

    #[test]
    fn extract_never_defaults_to_the_disk_itself() {
        let d = Path::new("corpus").join("DISK.adf");
        assert_eq!(
            extract_default(&d),
            Path::new("corpus").join("DISK").join("adventure")
        );
        let bare = Path::new("corpus").join("DISK");
        assert_eq!(
            extract_default(&bare),
            Path::new("corpus").join("DISK.d").join("adventure")
        );
    }

    #[test]
    fn a_sheet_too_big_is_refused_before_it_is_made() {
        // 1024 pictures at scale 64 overflowed u32 arithmetic.
        assert!(png_size(16 * (32 * 64 + 1) + 1, 64 * (16 * 64 + 1) + 1).is_err());
        assert!(png_size(u64::MAX, 2).is_err());
        assert_eq!(png_size(100, 50).unwrap(), (100, 50));
        assert!(scaled(32, 16, 64).is_ok());
    }

    #[test]
    fn outputs_must_differ_from_inputs_and_each_other() {
        let dir = std::env::temp_dir();
        let a = dir.join("acs-cli-distinct-in.txt");
        std::fs::write(&a, b"x").unwrap();
        let same = dir.join(".").join("acs-cli-distinct-in.txt");
        let e = distinct(&[("script", &a)], &[("--save", &same)]).unwrap_err();
        assert!(e.to_string().contains("same file as the script"), "{e}");
        let o = dir.join("acs-cli-distinct-out.json");
        let e = distinct(&[("script", &a)], &[("--save", &o), ("--trace", &o)]).unwrap_err();
        assert!(e.to_string().contains("same file as the --save"), "{e}");
        assert!(distinct(&[("script", &a)], &[("--save", &o)]).is_ok());
        let _ = std::fs::remove_file(&a);
    }

    #[test]
    fn io_errors_name_the_file() {
        let p = Path::new("no-such-dir-acs").join("x.bin");
        assert!(read(&p).unwrap_err().to_string().contains("x.bin"));
        assert!(write(&p, b"x").unwrap_err().to_string().contains("x.bin"));
    }

    #[test]
    fn dump_summary_is_text_only() {
        let mut f = test_fixture::Fixture::new(Platform::C64);
        f.header("SUM", "BY ME", "HI");
        let adv = decode(&f.build()).unwrap().adventure;
        let s = summary(&adv, true);
        assert!(s.starts_with("SUM"), "{s}");
        assert!(s.contains("\nthings:\n"), "{s}");
    }
}
