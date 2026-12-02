"""Package a desktop build of the viewer (docs/client.md 8).

Usage: python scripts/package.py BINARY OUTDIR --platform windows|macos|linux [--version V] [--stage DIR]

BINARY  the built viewer (acs-viewer or acs-viewer.exe)
OUTDIR  where the package goes: acs-viewer-V-windows-x64.zip,
        acs-viewer-V-macos-universal.zip (holding acs-viewer.app) or
        acs-viewer-V-linux-x64.tar.gz

Each holds the program, LICENSE, LICENSES/ and a README.txt. The project's
name comes from the workspace's description in Cargo.toml, never from
here. V defaults to the workspace version.

The files are staged first, in DIR/NAME/ (default: a temporary folder),
then scripts/check-forbidden-files.sh --dir runs over the staged folder
(it needs sh: Git Bash on Windows), and only then is the archive made,
from the staged files.
"""
import argparse, os, re, shutil, stat, subprocess, sys, tarfile, tempfile, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAMES = {"windows": "windows-x64", "macos": "macos-universal", "linux": "linux-x64"}
NOTES = {
    "windows": "Start acs-viewer.exe. Windows may warn that the publisher is unknown:\n"
               "choose More info, then Run anyway.",
    "macos": "The app is not signed by a registered developer, so macOS blocks it the\n"
             "first time. Open acs-viewer.app once and close the warning, then go to\n"
             "System Settings > Privacy & Security, choose Open Anyway beside\n"
             "acs-viewer, and confirm. After that it opens as usual. (On macOS 14 and\n"
             "earlier, right-clicking the app and choosing Open also works.)",
    "linux": "Start ./acs-viewer. It needs X11 or Wayland, OpenGL and ALSA (on Debian\n"
             "and Ubuntu: libgl1, libxkbcommon0 and libasound2).",
}


def workspace():
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    pkg = text.split("[workspace.package]", 1)[1]
    version = re.search(r'^version\s*=\s*"([^"]+)"', pkg, re.M).group(1)
    description = re.search(r'^description\s*=\s*"([^"]+)"', pkg, re.M).group(1)
    return version, description


def readme(description, version, platform):
    return f"""{description}
Version {version}, {NAMES[platform]}.

{NOTES[platform]}

The title screen offers First Voyage, a short tutorial adventure of our
own, built in. To play another, open an adventure you own (a C64 .d64 disk
image, an Amiga .adf disk image, a PC ADVEN.FPY or ADVEN.HRD, or an .advx
bundle) with Open..., or
drop it on the window. No adventure of EA's comes with this program, and
the files you open are read on your computer only.

The program is free software under the GNU GPL, version 3 or later
(LICENSE). Its documents are under the Creative Commons licenses in
LICENSES/. This project is not affiliated with or endorsed by Electronic
Arts.
"""


def info_plist(version):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>acs-viewer</string>
  <key>CFBundleIdentifier</key><string>io.github.dragynrain.acs-viewer</string>
  <key>CFBundleName</key><string>acs-viewer</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundleVersion</key><string>{version}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"""


def entries(binary, platform, version, description):
    """(path in the package, bytes, executable) for every file."""
    exe = binary.read_bytes()
    files = []
    if platform == "macos":
        app = "acs-viewer.app/Contents"
        files.append((f"{app}/MacOS/acs-viewer", exe, True))
        files.append((f"{app}/Info.plist", info_plist(version).encode(), False))
    else:
        files.append(("acs-viewer.exe" if platform == "windows" else "acs-viewer", exe, True))
    files.append(("README.txt", readme(description, version, platform).encode(), False))
    files.append(("LICENSE", (ROOT / "LICENSE").read_bytes(), False))
    for f in sorted((ROOT / "LICENSES").iterdir()):
        files.append((f"LICENSES/{f.name}", f.read_bytes(), False))
    return files


def stage(files, folder):
    """Write the package's files under folder; (path, file, executable) for each."""
    if folder.exists():
        shutil.rmtree(folder)
    staged = []
    for name, data, executable in files:
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        staged.append((name, path, executable))
    return staged


def check(folder):
    """The forbidden-file check over the staged folder; exits if it fails."""
    sh = shutil.which("sh")
    if not sh:
        sys.exit("package.py: sh not found (on Windows, run from Git Bash)")
    script = ROOT / "scripts" / "check-forbidden-files.sh"
    if subprocess.run([sh, script.as_posix(), "--dir", folder.as_posix()]).returncode != 0:
        sys.exit(f"package.py: the forbidden-file check failed on {folder}")


def sign(staged, folder):
    """Ad-hoc signs the staged macOS app (codesign, so macOS only) and adds
    the signature's files. Unsigned, a downloaded app on Apple silicon is
    reported as damaged; ad-hoc signed, macOS offers Open Anyway instead."""
    if sys.platform != "darwin":
        print("package.py: not on macOS, so the app is left unsigned")
        return staged
    app = folder / "acs-viewer.app"
    subprocess.run(["codesign", "--force", "--deep", "--sign", "-", str(app)], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    known = {name for name, _, _ in staged}
    for path in sorted(app.rglob("*")):
        name = path.relative_to(folder).as_posix()
        if path.is_file() and name not in known:
            staged.append((name, path, False))
    return staged


def archive(staged, out, base, platform):
    """The archive, from the staged files."""
    if platform == "linux":
        with tarfile.open(out, "w:gz") as t:
            for name, path, executable in staged:
                info = tarfile.TarInfo(f"{base}/{name}")
                info.size = path.stat().st_size
                info.mode = 0o755 if executable else 0o644
                with path.open("rb") as f:
                    t.addfile(info, f)
    else:
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
            for name, path, executable in staged:
                info = zipfile.ZipInfo(f"{base}/{name}", date_time=(2026, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                # Unix permissions, so the app's program stays executable.
                mode = 0o755 if executable else 0o644
                info.external_attr = (stat.S_IFREG | mode) << 16
                z.writestr(info, path.read_bytes())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("binary", type=Path)
    ap.add_argument("outdir", type=Path)
    ap.add_argument("--platform", choices=sorted(NAMES), required=True)
    ap.add_argument("--version")
    ap.add_argument("--stage", type=Path, help="folder to stage the files in (default: a temporary one)")
    args = ap.parse_args()
    version, description = workspace()
    version = args.version or version
    base = f"acs-viewer-{version}-{NAMES[args.platform]}"
    files = entries(args.binary, args.platform, version, description)
    args.outdir.mkdir(parents=True, exist_ok=True)
    out = args.outdir / f"{base}.{'tar.gz' if args.platform == 'linux' else 'zip'}"
    with tempfile.TemporaryDirectory() as tmp:
        folder = (args.stage or Path(tmp)) / base
        staged = stage(files, folder)
        if args.platform == "macos":
            staged = sign(staged, folder)
        check(folder)
        archive(staged, out, base, args.platform)
    print(f"{out} ({os.path.getsize(out) // 1024} KB, {len(files)} files)")


if __name__ == "__main__":
    main()
