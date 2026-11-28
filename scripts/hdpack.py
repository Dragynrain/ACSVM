"""Build, check and list the hashes for HD packs (docs/client.md 5).

Usage:
  python scripts/hdpack.py build ATLAS.png MANIFEST.json OUT.png
  python scripts/hdpack.py check PACK.png
  python scripts/hdpack.py hashes DUMP.json [--blank]

build   writes ATLAS with MANIFEST (the JSON object of client.md 5) in the
        iTXt chunk `acsvm-hd-pack`, after the same checks the viewer makes.
check   reads a pack back: its manifest, tile size and places.
hashes  prints each picture's hash from `acs dump FILE -o DUMP.json`, computed
        here from the client.md rule (a second implementation of it); blank
        pictures (one colour) are left out unless --blank.

A real adventure's dump and hash list come from its pictures: keep them
outside the repo. Needs Pillow.
"""
import argparse, json, re, sys
from PIL import Image, PngImagePlugin

KEYWORD = "acsvm-hd-pack"
VERSION = 1


def fnv1a64(data):
    h = 0xCBF29CE484222325
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def is_int(v):
    return isinstance(v, int) and not isinstance(v, bool)


def check_manifest(m, size):
    """The viewer's checks (crates/acs-viewer/src/hdpack.rs), and client.md 5's
    lowercase hashes: anything the viewer would refuse is refused here."""
    w, h = size
    if not isinstance(m, dict):
        sys.exit("the manifest is not a JSON object")
    if m.get("format") != KEYWORD or m.get("version") != VERSION:
        sys.exit(f"format {m.get('format')} version {m.get('version')}, not {KEYWORD} {VERSION}")
    if not isinstance(m.get("name"), str):
        sys.exit("the manifest has no name")
    if not isinstance(m.get("license", ""), str):
        sys.exit(f"license {m.get('license')!r} is not text")
    t = m.get("tile")
    if not is_int(t) or not 16 <= t <= 512 or w % t or h % t:
        sys.exit(f"tile {t} doesn't divide the {w} x {h} atlas")
    room = (w // t) * (h // t)
    tiles = m.get("tiles")
    if not isinstance(tiles, list):
        sys.exit("the manifest has no tiles list")
    for e in tiles:
        if not isinstance(e, dict):
            sys.exit(f"entry {e!r} is not an object")
        hx = e.get("hash")
        if not isinstance(hx, str) or not re.fullmatch(r"[0-9a-f]{16}", hx):
            sys.exit(f"hash {hx!r} is not 16 lowercase hex digits")
        at = e.get("at")
        if not is_int(at) or not 0 <= at < room:
            sys.exit(f"place {at!r} is past the atlas's {room}")
        if not isinstance(e.get("note", ""), (str, type(None))):
            sys.exit(f"note {e.get('note')!r} is not text")
    return room


def build(args):
    img = Image.open(args.atlas).convert("RGBA")
    m = json.load(open(args.manifest, encoding="utf-8-sig"))
    m.setdefault("format", KEYWORD)
    m.setdefault("version", VERSION)
    room = check_manifest(m, img.size)
    info = PngImagePlugin.PngInfo()
    info.add_itxt(KEYWORD, json.dumps(m, ensure_ascii=False))
    img.save(args.out, pnginfo=info)
    print(f"{args.out}: {len(m['tiles'])} entries, {room} places of {m['tile']} px")


def check(args):
    img = Image.open(args.pack)
    text = getattr(img, "text", {}).get(KEYWORD)
    if text is None:
        sys.exit(f"{args.pack}: no {KEYWORD} chunk: not a pack")
    m = json.loads(text)
    room = check_manifest(m, img.size)
    used = sorted({e["at"] for e in m["tiles"]})
    print(f"{m['name']} ({m.get('license') or 'no license given'}): {len(m['tiles'])} entries, "
          f"{len(used)} of {room} places used, {m['tile']} px tiles")


def hashes(args):
    d = json.load(open(args.dump, encoding="utf-8-sig"))
    a = d.get("adventure", d)
    rgb = [c["rgb"] for c in a["palette"]["colors"]]
    for n, p in enumerate(a["pictures"]):
        # Base-32 digits, as acs-core's de_rows reads them (0-9, a-v).
        rows = [[int(c, 32) for c in r] for r in p["rows"]]
        if not args.blank and len({v for r in rows for v in r}) <= 1:
            continue
        data = bytearray()
        for r in rows:
            for v in r:
                # Picture::to_rgba: a colour past the palette is black.
                c = rgb[v] if v < len(rgb) else (0, 0, 0)
                data += bytes((*c, 255)) * p["pixel_aspect"]
        print(f"{n}\t{fnv1a64(data):016x}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build")
    b.add_argument("atlas")
    b.add_argument("manifest")
    b.add_argument("out")
    c = sub.add_parser("check")
    c.add_argument("pack")
    h = sub.add_parser("hashes")
    h.add_argument("dump")
    h.add_argument("--blank", action="store_true")
    args = ap.parse_args()
    {"build": build, "check": check, "hashes": hashes}[args.cmd](args)


if __name__ == "__main__":
    main()
