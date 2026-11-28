// SPDX-License-Identifier: GPL-3.0-or-later

//! Extended adventure bundles (`docs/content.md` 2): one zip file holding
//! the manifest (`bundle.json`), the canonical model (`adventure.json`)
//! and optional Native HD art (`art/pictures.png`).
//!
//! The engine never sees a bundle, only the [`Adventure`] in it.

use acs_core::encode::{thing_props, PropFlags};
use acs_core::layout::{region as rl, world_map as wm};
use acs_core::limits::{self, Limits, Profile};
use acs_core::model::{PictureId, MODEL_VERSION};
use acs_core::Adventure;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

/// A bundle's file extension, without the dot. [choice] in content.md 2.
pub const EXTENSION: &str = "advx";
/// The manifest's `format`.
pub const FORMAT: &str = "acsvm-adventure";
/// The manifest version this reader reads and writes.
pub const VERSION: u32 = 1;

pub const MANIFEST: &str = "bundle.json";
pub const ADVENTURE: &str = "adventure.json";
pub const ART: &str = "art/pictures.png";

/// Rule features this engine knows (design.md, "What stays fixed in v1"):
/// `endings` alone.
pub const KNOWN_FEATURES: &[&str] = &[ENDINGS];

/// The end state (winning 4): listed exactly when the model has endings.
pub const ENDINGS: &str = "endings";

/// `bundle.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub byline: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub credits: Vec<String>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<ArtManifest>,
}

impl Manifest {
    /// A manifest for `adv` with no art or credits; its features are the
    /// ones its model needs (`endings` when it has endings).
    pub fn new(adv: &Adventure, license: &str) -> Manifest {
        Manifest {
            format: FORMAT.into(),
            version: VERSION,
            name: adv.name.clone(),
            byline: adv.byline.clone(),
            license: license.into(),
            credits: Vec::new(),
            features: if adv.endings.is_empty() {
                Vec::new()
            } else {
                vec![ENDINGS.into()]
            },
            art: None,
        }
    }
}

/// The manifest's `art` object: the atlas's tile size and where each
/// picture sits in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtManifest {
    pub tile: u32,
    pub pictures: Vec<ArtEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtEntry {
    pub picture: PictureId,
    pub at: u32,
}

/// Native HD art: the decoded atlas and each picture's place in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    /// Tile side in pixels.
    pub tile: u32,
    pub width: u32,
    pub height: u32,
    /// The atlas, RGBA, row by row.
    pub rgba: Vec<u8>,
    /// Picture number to atlas place; first entry wins.
    pub places: BTreeMap<PictureId, u32>,
}

impl Art {
    /// One picture's HD tile as RGBA (`tile * tile * 4` bytes), if it has one.
    pub fn picture(&self, picture: PictureId) -> Option<Vec<u8>> {
        let at = *self.places.get(&picture)?;
        let per_row = self.width / self.tile;
        let (x0, y0) = ((at % per_row) * self.tile, (at / per_row) * self.tile);
        let t = self.tile as usize;
        let mut out = Vec::with_capacity(t * t * 4);
        for y in 0..t {
            let start = ((y0 as usize + y) * self.width as usize + x0 as usize) * 4;
            out.extend_from_slice(&self.rgba[start..start + t * 4]);
        }
        Some(out)
    }
}

/// A loaded bundle.
#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    pub manifest: Manifest,
    pub adventure: Adventure,
    pub art: Option<Art>,
}

/// Why a bundle was refused (content.md 2, "Loading"). Each names the entry.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BundleError {
    #[error("not a bundle: {0}")]
    NotAZip(String),
    #[error("{entry}: missing")]
    Missing { entry: &'static str },
    #[error("{entry}: {message}")]
    Bad { entry: &'static str, message: String },
    #[error("{MANIFEST}: needs rule features this engine lacks: {}", .0.join(", "))]
    Features(Vec<String>),
}

fn bad(entry: &'static str, message: impl ToString) -> BundleError {
    BundleError::Bad {
        entry,
        message: message.to_string(),
    }
}

/// The four bytes every zip file starts with.
const ZIP_MAGIC: [u8; 4] = *b"PK\x03\x04";

/// Whether a file a user handed over is a bundle: its extension, or for a
/// name without it (a browser drop, a renamed file) the zip signature. No
/// original adventure file starts with it.
pub fn is_bundle(name: &str, bytes: &[u8]) -> bool {
    let ext = std::path::Path::new(name).extension().and_then(|e| e.to_str());
    ext.is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)) || bytes.starts_with(&ZIP_MAGIC)
}

/// True if an entry's path is one a bundle may hold (no `..`, leading `/`
/// or backslash).
fn safe_path(name: &str) -> bool {
    !name.starts_with('/') && !name.contains('\\') && !name.split('/').any(|p| p == "..")
}

/// Reads and checks a bundle; nothing loads in part.
pub fn read(bytes: &[u8]) -> Result<Bundle, BundleError> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| BundleError::NotAZip(e.to_string()))?;
    // Two entries of one name: which one a reader takes is up to the zip
    // library (this one keeps one name in its index), so the bundle could
    // mean two things. The central directory's own count tells.
    if central_count(bytes).is_some_and(|n| n != zip.len()) {
        return Err(BundleError::NotAZip("two entries share a name".into()));
    }
    let mut names = HashSet::new();
    for i in 0..zip.len() {
        let f = zip
            .by_index_raw(i)
            .map_err(|e| BundleError::NotAZip(e.to_string()))?;
        let name = f.name().map_err(|e| BundleError::NotAZip(e.to_string()))?;
        if !safe_path(&name) {
            return Err(BundleError::NotAZip(format!("unsafe entry path {name:?}")));
        }
        if !names.insert(name.to_string()) {
            return Err(BundleError::NotAZip(format!("entry {name:?} twice")));
        }
        if !matches!(
            f.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(BundleError::NotAZip(format!(
                "{name}: compression other than stored or deflate"
            )));
        }
    }
    let manifest_bytes = entry(&mut zip, MANIFEST)?.ok_or(BundleError::Missing { entry: MANIFEST })?;
    let adventure_bytes = entry(&mut zip, ADVENTURE)?.ok_or(BundleError::Missing { entry: ADVENTURE })?;
    let art_bytes = entry(&mut zip, ART)?;

    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|e| bad(MANIFEST, e))?;
    if manifest.format != FORMAT || manifest.version != VERSION {
        return Err(bad(
            MANIFEST,
            format!(
                "format {} version {}, not {FORMAT} {VERSION}",
                manifest.format, manifest.version
            ),
        ));
    }
    let lacking: Vec<String> = manifest
        .features
        .iter()
        .filter(|f| !KNOWN_FEATURES.contains(&f.as_str()))
        .cloned()
        .collect();
    if !lacking.is_empty() {
        return Err(BundleError::Features(lacking));
    }

    let adventure = adventure(&adventure_bytes)?;
    // Winning 4.5: the feature is listed exactly when there are endings.
    let listed = manifest.features.iter().any(|f| f == ENDINGS);
    if listed != !adventure.endings.is_empty() {
        return Err(bad(
            MANIFEST,
            if listed {
                "lists the endings feature, but the adventure has no endings"
            } else {
                "the adventure has endings, but the endings feature isn't listed"
            },
        ));
    }
    let art = match (&manifest.art, art_bytes) {
        (Some(m), Some(png)) => Some(art(m, &png, &adventure)?),
        (None, None) => None,
        (Some(_), None) => return Err(BundleError::Missing { entry: ART }),
        (None, Some(_)) => return Err(bad(MANIFEST, format!("no art object, but {ART} is present"))),
    };
    Ok(Bundle {
        manifest,
        adventure,
        art,
    })
}

/// The entry count the end of central directory record states, unless
/// it is a zip64 one (0xFFFF) or there is none to find.
fn central_count(bytes: &[u8]) -> Option<usize> {
    const EOCD: &[u8; 4] = b"PK\x05\x06";
    // The record is 22 bytes and a comment of up to 65,535 after it.
    let from = bytes.len().saturating_sub(22 + 0xFFFF);
    let at = bytes[from..].windows(4).rposition(|w| w == EOCD)? + from;
    let n = bytes.get(at + 10..at + 12)?;
    let n = u16::from_le_bytes([n[0], n[1]]);
    (n != 0xFFFF).then_some(usize::from(n))
}

fn entry(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &'static str) -> Result<Option<Vec<u8>>, BundleError> {
    let mut f = match zip.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(bad(name, e)),
    };
    // A cap on what an entry may grow to: a small deflated entry can
    // expand a thousandfold (a zip bomb), and the browser has one tab's
    // memory. The declared size is checked first, the bytes read anyway
    // (a declared size can lie).
    if f.size() > ENTRY_MAX {
        return Err(bad(name, format!("larger than {ENTRY_MAX} bytes unpacked")));
    }
    let mut out = Vec::new();
    (&mut f)
        .take(ENTRY_MAX + 1)
        .read_to_end(&mut out)
        .map_err(|e| bad(name, e))?;
    if out.len() as u64 > ENTRY_MAX {
        return Err(bad(name, format!("larger than {ENTRY_MAX} bytes unpacked")));
    }
    Ok(Some(out))
}

/// The most any one entry may hold unpacked: 64 MiB, far past any
/// adventure (an Extended model and a full atlas are a few MiB).
pub const ENTRY_MAX: u64 = 64 << 20;

/// The most a PNG may hold once decoded to RGBA: 256 MiB (8192 x 8192).
/// A PNG's header names its size, so a file of a few bytes can ask for
/// gigabytes; [`png_fits`] refuses that before anything is allocated.
pub const DECODED_MAX: u64 = 256 << 20;

/// Refuses a PNG whose decoded RGBA would pass [`DECODED_MAX`]. Call it
/// after `read_info` and before sizing the frame buffer.
pub fn png_fits(info: &png::Info) -> Result<(), String> {
    let bytes = u64::from(info.width) * u64::from(info.height) * 4;
    if bytes > DECODED_MAX {
        return Err(format!(
            "{} x {} pixels is past the {} MiB a picture may decode to",
            info.width,
            info.height,
            DECODED_MAX >> 20
        ));
    }
    Ok(())
}

/// The most items one room's list may hold (and each encounter area's, and
/// the open map's): four to a square of the largest Extended room, 32 x 32.
/// [choice] content.md 2.
pub const ROOM_ITEMS_MAX: usize = 4096;

/// The most endings an adventure may list. [choice] content.md 2.
pub const ENDINGS_MAX: usize = 256;

/// The most characters saved with an adventure (the engine's
/// `MAX_PLAYERS`, rules/characters 6.1).
pub const PLAYERS_MAX: usize = 4;

/// What the engine and the viewer index without checking, beyond the
/// counts [`limits::check`] covers (content.md 2, "Loading"): each
/// picture's pixels fill its rows (at most 16 by 16, a pixel 1 or 2
/// wide); each thing's fields fit its property bytes (weights, values,
/// powers, ranges, break chances, attack adjustments); the world map has
/// a square, its rows are all as wide as its first, every square names a
/// terrain it has, and the start is on it; there is a region, each
/// numbered by its place; each room's number is its place in its region's
/// list (rooms are looked up by place); each in-use resident stands inside
/// a room that is there (not on its wall), one to a square, no more to a
/// room than `limits.creatures_per_room`; and the lists no limit covers
/// stay within what the format and the rules hold.
fn shape(adv: &Adventure) -> Vec<String> {
    let mut out = Vec::new();
    let l = &adv.limits;
    for (i, p) in adv.pictures.iter().enumerate() {
        let ok = (1..=16).contains(&p.width)
            && (1..=16).contains(&p.height)
            && matches!(p.pixel_aspect, 1 | 2)
            && p.pixels.len() == p.width as usize * p.height as usize;
        if !ok {
            out.push(format!(
                "picture {i}: {}x{} (pixel {} wide) with {} pixels",
                p.width,
                p.height,
                p.pixel_aspect,
                p.pixels.len()
            ));
        }
    }
    for t in &adv.things {
        if let Err(e) = thing_props(&t.kind, PropFlags::from_raw(&t.raw)) {
            out.push(format!("thing {}: {e}", t.number));
        }
    }
    lists(adv, &mut out);
    world_shape(adv, &mut out);
    if adv.regions.is_empty() {
        out.push("no regions".into());
    }
    for (i, r) in adv.regions.iter().enumerate() {
        if r.number as usize != i + 1 {
            out.push(format!(
                "region {} numbered {}: regions go by their place in the list, from 1",
                i + 1,
                r.number
            ));
        }
    }
    for r in &adv.regions {
        for (i, room) in r.rooms.iter().enumerate() {
            if room.number as usize != i {
                out.push(format!(
                    "region {} room {i} numbered {}: rooms go by their place in the list",
                    r.number, room.number
                ));
            }
        }
        residents_shape(r, l, &mut out);
    }
    out
}

/// The lists no limit covers, each within what the format and the rules
/// hold (content.md 2).
fn lists(adv: &Adventure, out: &mut Vec<String>) {
    let l = &adv.limits;
    let mut cap = |what: String, found: usize, most: usize| {
        if found > most {
            out.push(format!("{what}: {found}, at most {most}"));
        }
    };
    // A creature owns each thing at most once.
    let things = l.things as usize;
    for c in &adv.creatures {
        cap(
            format!("creature {} possessions", c.number),
            c.possessions.len(),
            things,
        );
    }
    cap("players".into(), adv.players.len(), PLAYERS_MAX);
    for c in &adv.players {
        cap(
            format!("player {} possessions", c.number),
            c.possessions.len(),
            things,
        );
    }
    cap(
        "retired players".into(),
        adv.retired_players.len(),
        acs_core::layout::creatures::RETIRED_MAX,
    );
    for c in &adv.retired_players {
        cap(
            format!("retired player {} possessions", c.number),
            c.possessions.len(),
            things,
        );
    }
    cap("endings".into(), adv.endings.len(), ENDINGS_MAX);
    cap(
        "player pictures".into(),
        adv.player_pictures.len(),
        l.pictures as usize,
    );
    let w = &adv.world;
    for (i, c) in w.random_creatures.iter().enumerate() {
        cap(
            format!("world encounter {} possessions", i + 1),
            c.creature.possessions.len(),
            things,
        );
    }
    for (i, items) in w.area_items.iter().enumerate() {
        cap(
            format!("encounter area {} items", i + 1),
            items.len(),
            ROOM_ITEMS_MAX,
        );
    }
    cap("open map items".into(), w.open_map_items.len(), ROOM_ITEMS_MAX);
    cap("world exit points".into(), w.exit_points.len(), wm::DOOR_COUNT);
    cap(
        "world unknown_806".into(),
        w.unknown_806.len(),
        wm::AREA_DOORS_LEN,
    );
    for r in &adv.regions {
        let n = r.number;
        // A portal's parameter, one byte, indexes the door table.
        cap(format!("region {n} door table"), r.portal_table.len(), 256);
        cap(
            format!("region {n} unknown_59"),
            r.unknown_59.len(),
            rl::UNKNOWN_59_LEN,
        );
        // Stores 6: shelves for things 1..80 only.
        cap(format!("region {n} store lines"), r.store.len(), 80);
        for room in &r.rooms {
            cap(
                format!("region {n} room {} items", room.number),
                room.items.len(),
                ROOM_ITEMS_MAX,
            );
        }
        for (i, c) in r.random_creatures.iter().enumerate() {
            cap(
                format!("region {n} random creature {} possessions", i + 1),
                c.possessions.len(),
                things,
            );
        }
        for (i, c) in r.residents.iter().enumerate() {
            cap(
                format!("region {n} resident slot {i} possessions"),
                c.possessions.len(),
                things,
            );
        }
    }
    if w.area_items.len() != 4 {
        out.push(format!(
            "world area_items: {} lists, not the four encounter areas'",
            w.area_items.len()
        ));
    }
}

/// The world map: a square at least, even rows, known terrain, the start
/// on it.
fn world_shape(adv: &Adventure, out: &mut Vec<String>) {
    let w = &adv.world;
    let tiles = &w.tiles;
    let width = tiles.first().map_or(0, Vec::len);
    if width == 0 {
        out.push("world map: no squares".into());
        return;
    }
    if let Some(y) = tiles.iter().position(|row| row.len() != width) {
        out.push(format!(
            "world map row {y}: {} squares wide, the first {width}",
            tiles[y].len()
        ));
    }
    let unknown = tiles.iter().enumerate().find_map(|(y, row)| {
        row.iter()
            .position(|&t| t as usize >= w.terrain.len())
            .map(|x| (x, y, row[x]))
    });
    if let Some((x, y, t)) = unknown {
        out.push(format!(
            "world map square {x},{y}: terrain {t}, but the map has {}",
            w.terrain.len()
        ));
    }
    let (sx, sy) = (w.start.x as usize, w.start.y as usize);
    if sy >= tiles.len() || sx >= tiles[sy].len() {
        out.push(format!(
            "world start {sx},{sy}: off the {width} x {} map",
            tiles.len()
        ));
    }
}

/// Each in-use resident inside a room that is there, one to a square, no
/// more to a room than `limits.creatures_per_room`.
fn residents_shape(r: &acs_core::model::Region, l: &Limits, out: &mut Vec<String>) {
    let mut squares = HashSet::new();
    let mut per_room: BTreeMap<u8, usize> = BTreeMap::new();
    for c in r.residents.iter().filter(|c| c.in_use) {
        let at = format!(
            "region {} resident {} at {},{} in room {}",
            r.number, c.number, c.x, c.y, c.room
        );
        let Some(room) = r.rooms.get(c.room as usize).filter(|room| !room.deleted) else {
            out.push(format!("{at}: no such room"));
            continue;
        };
        let inside = c.x > 0
            && c.y > 0
            && u16::from(c.x) + 1 < u16::from(room.width)
            && u16::from(c.y) + 1 < u16::from(room.height);
        if !inside {
            out.push(format!(
                "{at}: not inside the room ({}x{}, walls included)",
                room.width, room.height
            ));
        }
        if !squares.insert((c.room, c.x, c.y)) {
            out.push(format!("{at}: a second creature on one square"));
        }
        *per_room.entry(c.room).or_default() += 1;
    }
    for (room, n) in per_room {
        if n > l.creatures_per_room as usize {
            out.push(format!(
                "region {} room {room}: {n} residents; limits.creatures_per_room is {}",
                r.number, l.creatures_per_room
            ));
        }
    }
}

fn adventure(bytes: &[u8]) -> Result<Adventure, BundleError> {
    #[derive(Deserialize)]
    struct Version {
        model_version: u32,
    }
    let v: Version = serde_json::from_slice(bytes).map_err(|e| bad(ADVENTURE, e))?;
    if v.model_version > MODEL_VERSION {
        return Err(bad(
            ADVENTURE,
            format!(
                "made by a newer version (model {}, this reader {MODEL_VERSION})",
                v.model_version
            ),
        ));
    }
    let adv: Adventure = serde_json::from_slice(bytes).map_err(|e| bad(ADVENTURE, e))?;
    if adv.profile != Profile::Extended {
        return Err(bad(
            ADVENTURE,
            "profile is classic; a bundle holds Extended adventures only",
        ));
    }
    let over = over_extended(&adv.limits);
    if !over.is_empty() {
        return Err(bad(
            ADVENTURE,
            format!("limits past Extended's: {}", over.join(", ")),
        ));
    }
    let violations = limits::check(&adv);
    if !violations.is_empty() {
        let list: Vec<String> = violations.iter().map(ToString::to_string).collect();
        return Err(bad(ADVENTURE, format!("over its limits: {}", list.join("; "))));
    }
    let shapes = shape(&adv);
    if !shapes.is_empty() {
        return Err(bad(ADVENTURE, format!("malformed: {}", shapes.join("; "))));
    }
    Ok(adv)
}

/// The limits in `l` that are larger than Extended's.
fn over_extended(l: &Limits) -> Vec<&'static str> {
    let e = Limits::EXTENDED;
    let pairs = [
        ("world_size", l.world_size, e.world_size),
        ("terrain_types", l.terrain_types, e.terrain_types),
        ("map_doors", l.map_doors, e.map_doors),
        ("regions", l.regions, e.regions),
        ("rooms_per_region", l.rooms_per_region, e.rooms_per_region),
        ("room_size", l.room_size, e.room_size),
        (
            "residents_per_region",
            l.residents_per_region,
            e.residents_per_region,
        ),
        (
            "random_creatures_per_region",
            l.random_creatures_per_region,
            e.random_creatures_per_region,
        ),
        ("creatures_per_room", l.creatures_per_room, e.creatures_per_room),
        ("things", l.things, e.things),
        ("creatures", l.creatures, e.creatures),
        ("creature_classes", l.creature_classes, e.creature_classes),
        ("pictures", l.pictures, e.pictures),
        ("long_messages", l.long_messages, e.long_messages),
        ("short_messages", l.short_messages, e.short_messages),
        ("name_length", l.name_length, e.name_length),
    ];
    pairs
        .iter()
        .filter(|(_, a, b)| a > b)
        .map(|(n, _, _)| *n)
        .collect()
}

fn art(m: &ArtManifest, png_bytes: &[u8], adv: &Adventure) -> Result<Art, BundleError> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| bad(ART, e))?;
    png_fits(reader.info()).map_err(|e| bad(ART, e))?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).map_err(|e| bad(ART, e))?;
    buf.truncate(frame.buffer_size());
    let px = &buf;
    // An RGBA atlas is kept as decoded, not copied: it may be 256 MiB.
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => std::mem::take(&mut buf),
        png::ColorType::Rgb => px
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => px
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        other => return Err(bad(ART, format!("colour type {other:?}"))),
    };
    let (width, height) = (frame.width, frame.height);
    if !(16..=512).contains(&m.tile) {
        return Err(bad(MANIFEST, format!("tile {} is outside 16 to 512", m.tile)));
    }
    if width % m.tile != 0 || height % m.tile != 0 {
        return Err(bad(
            ART,
            format!("tile {} doesn't divide the {width} x {height} atlas", m.tile),
        ));
    }
    let places_in_atlas = (width / m.tile) * (height / m.tile);
    let mut places = BTreeMap::new();
    for e in &m.pictures {
        if e.at >= places_in_atlas {
            return Err(bad(
                MANIFEST,
                format!(
                    "picture {} at place {}, past the atlas's {places_in_atlas}",
                    e.picture, e.at
                ),
            ));
        }
        if e.picture as usize >= adv.pictures.len() {
            return Err(bad(
                MANIFEST,
                format!(
                    "art for picture {}, but the adventure has {}",
                    e.picture,
                    adv.pictures.len()
                ),
            ));
        }
        places.entry(e.picture).or_insert(e.at);
    }
    Ok(Art {
        tile: m.tile,
        width,
        height,
        rgba,
        places,
    })
}

/// Writes a bundle: manifest, model, then art, deflated with fixed
/// timestamps, so the same bundle always makes the same bytes. The
/// manifest's `art` object is written from `bundle.art`.
pub fn write(bundle: &Bundle) -> Result<Vec<u8>, BundleError> {
    let mut manifest = bundle.manifest.clone();
    manifest.art = bundle.art.as_ref().map(|a| ArtManifest {
        tile: a.tile,
        pictures: a
            .places
            .iter()
            .map(|(&picture, &at)| ArtEntry { picture, at })
            .collect(),
    });
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::DEFAULT);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let io = |e: std::io::Error| BundleError::NotAZip(e.to_string());
    let z = |e: zip::result::ZipError| BundleError::NotAZip(e.to_string());

    let json = serde_json::to_vec_pretty(&manifest).map_err(|e| bad(MANIFEST, e))?;
    zip.start_file(MANIFEST, options).map_err(z)?;
    zip.write_all(&json).map_err(io)?;

    let json = serde_json::to_vec_pretty(&bundle.adventure).map_err(|e| bad(ADVENTURE, e))?;
    zip.start_file(ADVENTURE, options).map_err(z)?;
    zip.write_all(&json).map_err(io)?;

    if let Some(a) = &bundle.art {
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, a.width, a.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().map_err(|e| bad(ART, e))?;
            w.write_image_data(&a.rgba).map_err(|e| bad(ART, e))?;
        }
        zip.start_file(ART, options).map_err(z)?;
        zip.write_all(&png_bytes).map_err(io)?;
    }
    Ok(zip.finish().map_err(z)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_paths_are_refused() {
        assert!(safe_path("art/pictures.png"));
        assert!(!safe_path("../x"));
        assert!(!safe_path("art/../../x"));
        assert!(!safe_path("/etc/x"));
        assert!(!safe_path("art\\x"));
    }

    #[test]
    fn bundles_are_told_by_extension_or_signature() {
        assert!(is_bundle("x.ADVX", b""));
        assert!(is_bundle("upload", b"PKrest"));
        assert!(!is_bundle("GAME.D64", &[0; 8]));
    }

    #[test]
    fn nothing_is_past_extended_in_extended() {
        assert!(over_extended(&Limits::EXTENDED).is_empty());
        assert!(over_extended(&Limits::CLASSIC).is_empty());
    }
}
