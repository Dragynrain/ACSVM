# SPDX-License-Identifier: GPL-3.0-or-later
"""Clean-room guard: a PreToolUse hook (docs/research/README.md 4 and 7).

Reads the hook payload on stdin and denies tool calls that would break the
clean room. One mode per role, given as the first argument:

  implementer  every session in the repo: never touch research/*/notes/
               (no reads, no recursive search, listing, copy or archive
               that would reach them), never touch EA's program disks
               (advcnst*), the Amiga version's program files (ACS.EXE,
               acs.1 to acs.4, ACS.dat), its disk images
               (AdventureConstructionSet_*.adf) or the Kickstart ROM, nor
               the rpgcodex "00 Main Master Disks" folders (EA's disks
               under other names), and no wildcard or recursive reach into
               a corpus folder that holds any of them.
  spec-only    the engine implementer: as implementer, and nothing under
               ACSVM-research/research/ at all (no findings, no inputs, no
               shell started there), no research briefs, and no recursive
               search whose root holds docs/research/ unless a glob or file
               type keeps it off the briefs: it implements from docs/rules/.
  researcher   sessions in the research folder: never write into the repo,
               read only its docs/, and no shell command that names it.

The checks are a tripwire behind the instructions, not a sandbox. They look
at paths in tool inputs and at every word of a shell command, resolved
against each directory the command may run in (its cwd and every cd,
pushd, Set-Location or git -C in it). A path is checked in each of its
spellings: Git Bash /d/, long-path \\\\?\\ and UNC forms (\\\\host\\d$),
drive-relative D:x, 8.3 short names, trailing dots and spaces, NTFS
:stream suffixes, and on Windows the real path through junctions, links
and subst drives. A shell word's wildcards are resolved against the disk
(names only, within a time budget). Anything the hook cannot check in time,
or any error, is denied. Test cases: scripts/hooks/test_cleanroom.py.
"""
from __future__ import annotations

import fnmatch
import json
import os
import re
import shlex
import sys
import time
from urllib.parse import unquote, urlparse

REPO = "d:/projects/acsvm"
RESEARCH = "d:/projects/acsvm-research"
TOPICS = RESEARCH + "/research"
CORPUS = RESEARCH + "/corpus"
AMIGA = CORPUS + "/amiga"
BRIEFS = REPO + "/docs/research"
WORKTREES = REPO + "/.claude/worktrees"

PATH_FIELDS = ("file_path", "path", "notebook_path")
# Shell-like tools and the field holding their command.
SHELL_TOOLS = ("Bash", "PowerShell", "Monitor", "mcp__terminal__run_in_terminal")
FILE_TOOLS = ("Read", "Edit", "Write", "NotebookEdit", "Grep", "Glob")
WRITE_TOOLS = ("Write", "Edit", "NotebookEdit")
SPEC_ONLY_AGENTS = ("engine-implementer",)

# Wall-clock budget for one check (the hook's own timeout is 10 s, and a
# hook that times out lets the call through): past it the call is denied.
BUDGET_S = 5.0
EXPAND_MAX = 20000  # names one wildcard word may expand to
WALK_MAX = 20000    # names a corpus walk may look at

ADV_WHY = "EA's program disks (advcnst*) are for researcher sessions only"
AMIGA_WHY = "EA's Amiga program files, its disks and the Kickstart ROM are for researcher sessions only"
MASTER_WHY = "the corpus's Main Master disks are EA's own, for researcher sessions only"
NOTES_WHY = "a research notes folder"
SPEC_RES_WHY = "the engine implementer works from docs/rules/ only, not the research folder"
SPEC_BRIEF_WHY = "the engine implementer works from docs/rules/ only, not research briefs"
REPO_WHY = "researchers do not run commands on the ACSVM repository; read its docs/ with the Read tool"

# EA's Amiga program files, its release disks (which hold them) and the
# Kickstart ROM, by file name.
AMIGA_PROGRAM = re.compile(
    r"^(acs\.exe|acs\.[1-4]|acs\.dat|kick[^/]*\.rom|adventureconstructionset[^/]*\.adf)$"
)

# The rpgcodex collection's "00 Main Master Disks" folders (C64 and Amiga):
# EA's own disks under other names (the C64 program disk, Rivers of Light,
# the builder sets, "... (Main Master).d64", "... (Master).d64") and a
# blank Amiga disk. Matched on the lower-case, forward-slash text, with up to
# three other characters between the words (`main\ master`, `main*master`).
# Not a git range or refspec (`main..master`, `main:master`).
MASTER = re.compile(r"main(?![.:]{1,3}master)\W{1,3}master|\(master\)\.d64")

# Commands that make another name for a folder: links, junctions, subst
# drives, PowerShell drives, shares.
LINK = re.compile(
    r"\bmklink\b|\bsubst\b|(^|[\s;|&(])ln(\s|$)|\bnew-psdrive\b|\bndr\b|\bmount\b"
    r"|\bfsutil\b|\bjunction(64)?\b|\bnet\s+(use|share)\b|\bnew-smbshare\b"
    r"|\bnew-item\b.*\b(junction|symboliclink|hardlink)\b|\bni\b.*\b(junction|symboliclink|hardlink)\b"
)

# Words a shell expands at run time: variables, command substitution,
# PowerShell's backtick escape, cmd's %VAR%.
EXPANSION = re.compile(r"\$|`|%[a-z_][a-z0-9_]*%")


class Budget(Exception):
    """The check ran out of time or names."""


class Deny(Exception):
    """A wildcard walk reached a forbidden folder; args[0] is why."""


_deadline = [float("inf")]


def tick() -> None:
    if time.monotonic() > _deadline[0]:
        raise Budget()


# Disk access goes through these, so the tests can take the disk away
# (test_cleanroom.py --disk-free, as in CI).
WINDOWS = os.name == "nt"


def _exists(p: str) -> bool:
    try:
        return os.path.exists(p)
    except (OSError, ValueError):
        return False


def _listdir(p: str) -> list[str]:
    try:
        return os.listdir(p)
    except (OSError, ValueError):
        return []


def _isdir(p: str) -> bool:
    try:
        return os.path.isdir(p)
    except (OSError, ValueError):
        return False


def _walk(p: str):
    return os.walk(p)


def _realpath(p: str) -> str:
    return os.path.realpath(p)


def _long_name(p: str) -> str:
    """The long form of an 8.3 short path (Windows only)."""
    try:
        import ctypes

        buf = ctypes.create_unicode_buffer(32768)
        n = ctypes.windll.kernel32.GetLongPathNameW(p.replace("/", "\\"), buf, 32768)
        return buf.value if 0 < n < 32768 else p
    except Exception:
        return p


# --- paths -----------------------------------------------------------------

def under(p: str, root: str) -> list[str] | None:
    """Segments of p below root, or None when p is not inside root."""
    root = root.rstrip("/")
    if p.rstrip("/") == root:
        return []
    if p.startswith(root + "/"):
        return [s for s in p[len(root) + 1:].split("/") if s]
    return None


def related(p: str, root: str) -> bool:
    """p is inside root, or holds it."""
    return under(p, root) is not None or under(root, p) is not None


def braces(pat: str, limit: int = 64) -> list[str]:
    """A glob's {a,b} alternatives spelled out (fnmatch knows no braces)."""
    m = re.search(r"\{([^{}]*)\}", pat)
    if not m:
        return [pat]
    out: list[str] = []
    for alt in m.group(1).split(","):
        out.extend(braces(pat[: m.start()] + alt + pat[m.end():], limit))
        if len(out) > limit:
            raise Budget()
    return out


def matches_notes(seg: str) -> bool:
    return seg == "notes" or any(fnmatch.fnmatchcase("notes", s) for s in braces(seg))


GLOB_CHARS = "*?["


def has_glob(s: str) -> bool:
    return any(ch in s for ch in GLOB_CHARS)


def clean_seg(seg: str) -> str:
    """One path segment as Windows reads it: no :stream suffix, no trailing
    dots or spaces."""
    if seg in (".", ".."):
        return seg
    seg = seg.split(":", 1)[0].rstrip(" .")
    return seg or "."


# Long names whose 8.3 short forms a path may use in their place.
ALIASED = (
    "acsvm-research", "00 main master disks", "adventureconstructionset",
    "adventureconstructionset_a.adf", "adventureconstructionset_b.adf",
)
SHORT = re.compile(r"^([^~/]{1,6})~\d{1,6}(?:\.([^./]{0,3}))?$")


def short_aliases(seg: str) -> list[str]:
    m = SHORT.match(seg)
    if not m:
        return []
    stem, ext = m.group(1), m.group(2) or ""
    out = []
    for name in ALIASED:
        base, dot, e = name.rpartition(".")
        if not dot:
            base, e = name, ""
        squashed = re.sub(r"[ .]", "", base)
        if squashed.startswith(stem) and e[:3] == ext:
            out.append(name)
    return out


def lex_forms(p: str, cwd: str) -> list[str]:
    """p as absolute, lower case, forward-slash paths (d:/... or //host/share/...),
    lexically; a drive-relative path gives both of its readings."""
    if "\x00" in p:
        raise ValueError("a NUL character in a path")
    p = p.strip().strip("'\"").replace("\\", "/")
    if p.lower().startswith("file:"):
        u = urlparse(p)
        host = u.netloc if u.netloc.lower() not in ("", "localhost") else ""
        p = unquote(u.path)
        p = re.sub(r"^/([a-zA-Z]:)", r"\1", p)
        if host:
            p = "//" + host + p
    # Windows' long-path and device forms: //?/D:/..., //./D:/..., //?/UNC/...
    m = re.match(r"^//[?.]/(.*)$", p)
    if m:
        p = m.group(1)
        if p.lower().startswith("unc/"):
            p = "//" + p[4:]
        else:
            # A volume by GUID or device name: assume the research drive.
            p = re.sub(r"(?i)^(volume\{[^}]*\}|globalroot/device/[^/]+|harddiskvolume\d+)(?=/|$)", "d:", p)
    # An administrative share of a drive on any host: //localhost/d$/...
    m = re.match(r"^//[^/]+/([a-zA-Z])\$(?=/|$)(.*)$", p)
    if m:
        p = m.group(1) + ":" + (m.group(2) or "/")
    # Git Bash /d/..., WSL /mnt/d/..., Cygwin /cygdrive/d/...
    m = re.match(r"^/(?:mnt/|cygdrive/)?([a-zA-Z])(?=/|$)", p)
    if m:
        p = m.group(1) + ":" + p[m.end():]
    cwd = cwd.replace("\\", "/").rstrip("/")
    if re.match(r"^[a-zA-Z]:/", p) or p.startswith("//"):
        bases = [p]
    elif re.match(r"^[a-zA-Z]:", p):
        # Drive-relative D:x: the drive's own current folder (the cwd when
        # it is on that drive) or its root.
        bases = [p[:2] + "/" + p[2:]]
        if cwd[:2].lower() == p[:2].lower():
            bases.insert(0, cwd + "/" + p[2:])
    elif p.startswith("/"):
        bases = [cwd[:2] + p] if re.match(r"^[a-zA-Z]:", cwd) else [cwd + p]
    else:
        bases = [cwd + "/" + p]
    out = []
    for b in bases:
        if b.startswith("//"):
            segs = b[2:].split("/")
            prefix, segs = "//" + "/".join(segs[:2]), segs[2:]
        else:
            prefix, segs = b[:2], b[2:].split("/")
        parts: list[str] = []
        for seg in segs:
            seg = clean_seg(seg) if seg else ""
            if seg in ("", "."):
                continue
            if seg == "..":
                if parts:
                    parts.pop()
                continue
            parts.append(seg)
        out.append((prefix + "/" + "/".join(parts)).lower())
    return out


def aliases(p: str) -> list[str]:
    """p and the other names it may stand for: 8.3 short names spelled out,
    and the research folder wherever its name appears (another drive, a
    share, a link's target)."""
    out = [p]
    segs = p.split("/")
    for i, seg in enumerate(segs):
        for name in short_aliases(seg):
            out.append("/".join(segs[:i] + [name] + segs[i + 1:]))
    for q in list(out):
        s = q.split("/")
        # The research folder's name, or a wildcard that matches it.
        # (A bare `*` counts only in d:/projects, the research folder's home.)
        idx = [i for i, seg in enumerate(s) if seg == "acsvm-research"
               or (has_glob(seg) and any(fnmatch.fnmatchcase("acsvm-research", b) for b in braces(seg))
                   and (len(re.sub(r"[*?\[\]{},!]", "", seg)) >= 2 or "/".join(s[:i]) == "d:/projects"))]
        if idx:
            rest = s[idx[-1] + 1:]
            out.append(RESEARCH + ("/" + "/".join(rest) if rest else ""))
    seen: list[str] = []
    for q in out:
        if q not in seen:
            seen.append(q)
    return seen


def resolve(p: str) -> str | None:
    """p through the disk: junctions, links, subst drives and 8.3 names of
    its longest existing prefix (Windows only)."""
    if not WINDOWS or has_glob(p):
        return None
    segs = p.split("/")
    for k in range(len(segs), 0, -1):
        tick()
        head = "/".join(segs[:k])
        if re.match(r"^[a-z]:$", head):
            head += "/"
        if not head or head == "/" or not _exists(head):
            continue
        real = _long_name(_realpath(head))
        rest = "/".join(segs[k:])
        full = real.replace("\\", "/").rstrip("/") + ("/" + rest if rest else "")
        r = lex_forms(full, "c:/")[0]
        return r if r != p else None
    return None


def norm_all(p: str, cwd: str) -> list[str]:
    """Every spelling of p the checks look at."""
    out: list[str] = []
    for v in lex_forms(p, cwd):
        for a in aliases(v):
            if a not in out:
                out.append(a)
        r = resolve(v)
        if r:
            for a in aliases(r):
                if a not in out:
                    out.append(a)
    return out


def norm(p: str, cwd: str) -> str:
    """Absolute, lower case, forward slashes, d:/ drive form."""
    return lex_forms(p, cwd)[0]


def glob_walk(full: str) -> list[str]:
    """The paths a lexical wildcard path names (names only), in budget."""
    segs = full.split("/")
    first = next(i for i, s in enumerate(segs) if has_glob(s))
    dirs = ["/".join(segs[:first]) or "/"]
    near = related(dirs[0], RESEARCH)
    count = 0

    def listing(d: str) -> list[str]:
        # The hook never lists a folder the session may not see.
        for a in aliases(d):
            why = notes_risk(a, False) or (MASTER_WHY if MASTER.search(a) else None)
            if why:
                raise Deny(why)
        return _listdir(d)

    for seg in segs[first:]:
        new: list[str] = []
        if seg == "**":
            stack = list(dirs)
            while stack:
                d = stack.pop()
                new.append(d)
                for name in listing(d):
                    tick()
                    count += 1
                    if count > EXPAND_MAX:
                        if near:
                            raise Budget()
                        return new
                    sub = d.rstrip("/") + "/" + name.lower()
                    if _isdir(sub):
                        stack.append(sub)
        elif has_glob(seg):
            for d in dirs:
                for name in listing(d):
                    tick()
                    if fnmatch.fnmatchcase(name.lower(), seg):
                        count += 1
                        if count > EXPAND_MAX:
                            if near:
                                raise Budget()
                            return new
                        new.append(d.rstrip("/") + "/" + name.lower())
        else:
            new = [d.rstrip("/") + "/" + seg for d in dirs]
        dirs = new
        if not dirs:
            break
    return dirs


def expand(p: str, cwd: str) -> list[str]:
    """The real paths a wildcard path names, so a pattern can't hide a
    name the checks look for (`ACSVM-r*`, a disk name cut short, `ACS.E*`).
    Only names are listed, here in the hook; nothing is read."""
    if not any(ch in p for ch in GLOB_CHARS + "{"):
        return []
    tick()
    out: list[str] = []
    for pat in braces(p):
        forms = lex_forms(pat, cwd)
        for full in list(forms):
            # The wildcard's fixed folder through links and short names too.
            segs = full.split("/")
            k = next((i for i, s in enumerate(segs) if has_glob(s)), len(segs))
            r = resolve("/".join(segs[:k]))
            if r:
                forms.append(r.rstrip("/") + "/" + "/".join(segs[k:]))
        for full in forms:
            if not has_glob(full):
                out.append(full)
                continue
            for f in glob_walk(full):
                out.extend(aliases(f))
    return out


def glob_re(pat: str) -> re.Pattern:
    """A path glob as a regex: * and ? within a segment, ** across them."""
    out, i = "", 0
    while i < len(pat):
        if pat.startswith("**", i):
            i += 2
            if i < len(pat) and pat[i] == "/":
                i += 1
                out += "(?:.*/)?"
            else:
                out += ".*"
            continue
        c = pat[i]
        if c == "*":
            out += "[^/]*"
        elif c == "?":
            out += "[^/]"
        elif c == "[" and pat.find("]", i + 1) > 0:
            j = pat.find("]", i + 1)
            inner = pat[i + 1:j]
            if inner.startswith("!"):
                inner = "^" + inner[1:]
            out += "[" + inner.replace("\\", "\\\\") + "]"
            i = j
        else:
            out += re.escape(c)
        i += 1
    try:
        return re.compile(out + r"\Z")
    except re.error:
        return re.compile(fnmatch.translate(pat))


# --- what a path may reach -------------------------------------------------

def repo_rel(p: str) -> list[str] | None:
    """Segments of p inside the repository or one of its worktrees."""
    rel = under(p, REPO)
    if rel is not None and rel[:2] == [".claude", "worktrees"] and len(rel) >= 3:
        return rel[3:]
    return rel


def brief_dirs(root: str) -> list[str]:
    """The docs/research folders a recursive search from root could reach."""
    out = [BRIEFS]
    rel = under(root, WORKTREES)
    if rel:
        out.append(WORKTREES + "/" + rel[0] + "/docs/research")
    elif rel is not None or under(WORKTREES, root) is not None:
        out.append(WORKTREES + "/zz/docs/research")
    return out


def reaches_briefs(root: str) -> list[str]:
    """Brief folders inside (or equal to) the recursive root."""
    return [b for b in brief_dirs(root) if under(b, root) is not None]


def notes_risk(p: str, recursive: bool) -> str | None:
    """Why p (in the research folder) could reach a notes folder."""
    rel = under(p, RESEARCH)
    if rel is None:
        return None
    if rel and rel[0] == "research":
        if any(seg == "notes" for seg in rel[1:]):
            return NOTES_WHY
        if len(rel) >= 3 and matches_notes(rel[2]):
            return NOTES_WHY
    if recursive:
        # The root, research/ and research/TOPIC/ all contain notes below.
        if len(rel) == 0 or (rel[0] == "research" and len(rel) <= 2):
            if len(rel) == 2 and not has_glob(rel[1]):
                return "a recursive search over a research topic (its notes are inside)"
            return "a recursive search over the research folder (notes are inside)"
    return None


def amiga_risk(p: str, recursive: bool) -> str | None:
    """Why p could reach the Amiga program files or the Kickstart ROM."""
    seg = p.rsplit("/", 1)[-1]
    if AMIGA_PROGRAM.match(seg):
        return AMIGA_WHY
    rel = under(p, AMIGA)
    if rel is not None and rel[:1] != ["adventures"] and (recursive or has_glob(seg)):
        return AMIGA_WHY
    return None


def tree_has_forbidden(root: str) -> bool:
    """A folder below the corpus holds a forbidden name (or is too big to tell)."""
    n = 0
    for _, dirnames, filenames in _walk(root):
        for name in dirnames + filenames:
            tick()
            n += 1
            if n > WALK_MAX:
                return True
            low = name.lower()
            if "advcnst" in low or MASTER.search(low) or AMIGA_PROGRAM.match(low):
                return True
    return False


def corpus_risk(p: str, recursive: bool) -> str | None:
    """A recursive reach into a corpus folder that holds EA's disks or files."""
    if not recursive:
        return None
    rel = under(p, CORPUS)
    if rel is None:
        return None
    if rel[:2] == ["amiga", "adventures"] and not has_glob(p):
        return None
    if len(rel) <= 1 or rel[0] in ("c64", "amiga") and len(rel) == 1 or has_glob(p):
        return "a recursive search over a corpus folder that holds EA's disks"
    if tree_has_forbidden(p):
        return "a recursive search over a corpus folder that holds EA's disks"
    return None


def path_why(mode: str, p: str, recursive: bool, limited: bool = False) -> str | None:
    """Why the implementer modes may not reach p. `limited`: a recursive
    search kept off .md briefs by its glob or file type."""
    if "advcnst" in p:
        return ADV_WHY
    if MASTER.search(p):
        return MASTER_WHY
    why = notes_risk(p, recursive) or amiga_risk(p, recursive) or corpus_risk(p, recursive)
    if why:
        return why
    if recursive and under(RESEARCH, p) is not None:
        return "a recursive search over a folder that holds the research folder"
    if mode == "spec-only":
        if under(p, TOPICS) is not None:
            return SPEC_RES_WHY
        rel = repo_rel(p)
        if rel and rel[:2] == ["docs", "research"] and rel[2:] != ["readme.md"]:
            return SPEC_BRIEF_WHY
        if recursive and not limited and reaches_briefs(p):
            return "the engine implementer's recursive search would reach the research briefs; search crates/ or docs/rules/"
    return None


def researcher_why(p: str, tool: str) -> str | None:
    rel = under(p, REPO)
    if rel is None:
        return None
    if tool in WRITE_TOOLS:
        return "researchers never write to the ACSVM repository"
    if not rel or rel[0] != "docs":
        return "researchers read only the repository's docs/ (never crates/ or the rest)"
    return None


# --- shell commands --------------------------------------------------------

SEP = re.compile(r"\|\||&&|\|&|;|\||\r?\n|(?<![<>&0-9])&(?![>&])|\$\(|`|\(|\)")
WRAPPERS = {
    "sudo", "env", "time", "nice", "nohup", "command", "builtin", "exec", "xargs",
    "call", "start", "cmd", "cmd.exe", "/c", "/k", "bash", "sh", "zsh", "powershell",
    "pwsh", "-command", "-c", "&", ".", "start-process", "invoke-expression", "iex",
    "wsl", "--",
}
CD = {"cd", "chdir", "pushd", "set-location", "sl", "push-location"}
DIR_FLAGS = {"-C", "--directory", "--cwd", "--git-dir", "--work-tree", "-workingdirectory", "-wd"}
# Tools that walk a tree whatever their flags (copy, sync, archive, search).
ALWAYS_WALK = {
    "rg", "ag", "ack", "find", "fd", "fdfind", "tree", "du", "rsync", "tar", "bsdtar",
    "7z", "7za", "7zr", "zip", "robocopy", "xcopy", "compress-archive", "copy-item",
    "cpi", "copy", "scp",
}
# Tools that search the current folder when given no folder.
CWD_DEFAULT = {
    "rg", "ag", "ack", "find", "fd", "fdfind", "tree", "du", "grep", "egrep", "fgrep",
    "ls", "dir", "gci", "get-childitem", "findstr", "select-string", "sls",
}
GREP_LIKE = {"grep", "egrep", "fgrep", "rg", "ag", "ack", "findstr", "select-string", "sls"}
# Flags whose value is a name pattern matched inside the tree, not a path.
PATTERN_FLAGS = {
    "-name", "-iname", "-path", "-ipath", "-wholename", "-iwholename", "-regex",
    "-iregex", "-lname", "-ilname", "--include", "--exclude", "--exclude-dir",
    "--glob", "-g", "--iglob", "-filter", "-include", "-exclude", "-e", "--regexp",
    "-pattern", "--type-add",
}
PS_RECURSE = re.compile(r"^-r(e(c(u(r(s(e)?)?)?)?)?)?(:\$?true)?$")


def is_recursive_flag(a: str, name: str) -> bool:
    low = a.lower()
    if PS_RECURSE.match(low) or low in ("-depth", "-s", "/s", "/e", "/mir", "--recursive", "--archive"):
        return True
    if "recurs" in low and low.startswith(("-", "/")):
        return True
    if re.fullmatch(r"-[a-zA-Z]{1,4}", a) and "r" in low and low != "-raw":
        return True
    if name in ("cp", "scp", "rsync") and re.fullmatch(r"-[a-zA-Z]{1,6}", a) and "a" in a:
        return True
    return False


def split_tokens(seg: str) -> list[str]:
    try:
        return shlex.split(seg, posix=False)
    except ValueError:
        return seg.split()


def word_forms(t: str) -> list[str]:
    """A token's readings: as written, unquoted, unescaped, split at = , < >."""
    forms = [t.strip("'\"")]
    plain = re.sub(r"['\"`]", "", t)
    if plain not in forms:
        forms.append(plain)
    out: list[str] = []
    for f in forms:
        for x in [f] + re.split(r"[<>=,]", f):
            x = x.strip("'\"")
            if x and x not in out:
                out.append(x)
        m = re.match(r"^-\w+:(.+)$", f)
        if m and m.group(1) not in out:
            out.append(m.group(1))
    return out


def shell_check(mode: str, cmd: str, cwd: str) -> str | None:
    if "\x00" in cmd:
        raise ValueError("a NUL character in a command")
    low = cmd.lower().replace("\\", "/")
    plain = re.sub(r"['\"`]", "", low)
    squash = re.sub(r"[^a-z0-9~]", "", cmd.lower())
    guarded = mode in ("implementer", "spec-only")
    names_lit = "acsvmresearch" in squash or bool(re.search(r"acsvm-?~\d", low))

    # Cheap literal checks first, before anything touches the disk.
    if guarded:
        if "advcnst" in squash:
            return ADV_WHY
        if MASTER.search(low) or MASTER.search(plain):
            return MASTER_WHY
        if names_lit and EXPANSION.search(low):
            return "a command that names the research folder and builds words at run time ($, backticks, %VAR%)"
        if names_lit and LINK.search(low):
            return "a command that would make another name (link, junction, drive) for the research folder"
        if mode == "spec-only" and "acsvmresearchresearch" in squash:
            return SPEC_RES_WHY
        if mode == "spec-only" and "docs/research/" in plain and "docs/research/readme.md" not in plain:
            return SPEC_BRIEF_WHY

    cwds = norm_all(cwd, cwd)
    all_cwds = list(cwds)
    entries: list[tuple[str, bool]] = []
    words: list[str] = []
    pending: list[tuple[str, list[str], bool]] = []   # wildcard words to expand later
    for seg in SEP.split(cmd):
        toks = [t for t in split_tokens(seg) if t]
        if not toks:
            continue
        i, wrapped = 0, False
        while i < len(toks):
            t = toks[i].strip("'\"").lower()
            if re.match(r"^[a-z_][a-z0-9_]*=", t) or t in WRAPPERS:
                wrapped = True
                i += 1
            elif wrapped and t.startswith("-") and t not in CD:
                i += 1
            else:
                break
        name = ""
        if i < len(toks):
            name = re.sub(r"\.(exe|cmd|bat|com)$", "", toks[i].strip("'\"").replace("\\", "/").rsplit("/", 1)[-1].lower())
        args = toks[i + 1:]
        seg_cwds = list(cwds)
        if name in CD:
            target = next((a for a in args if not a.startswith("-")), "")
            target = target.strip("'\"")
            if target and target not in ("-", "~"):
                new = [v for c in cwds for v in norm_all(target, c)]
                new += [v for c in cwds for v in expand(target, c)]
                cwds = cwds + [v for v in new if v not in cwds]
                all_cwds += new
                seg_cwds = cwds
        for j, a in enumerate(args):
            al = a.lower()
            val = None
            if (a in DIR_FLAGS or al in DIR_FLAGS) and j + 1 < len(args):
                val = args[j + 1]
            elif "=" in a and al.split("=", 1)[0] in DIR_FLAGS:
                val = a.split("=", 1)[1]
            if val:
                new = [v for c in cwds for v in norm_all(val, c)]
                seg_cwds = seg_cwds + new
                all_cwds += new
        git_grep = name == "git" and "grep" in [a.lower() for a in args]
        rec = name in ALWAYS_WALK or git_grep or any(is_recursive_flag(a, name) for a in args)
        # Operands: words that are not flags, flag values or a grep pattern.
        operands: list[str] = []
        skip_next = False
        pattern_skipped = not (name in GREP_LIKE or git_grep)
        noexpand: set[int] = set()
        for j, a in enumerate(args):
            if skip_next:
                skip_next = False
                noexpand.add(j)
                continue
            al = a.lower()
            if al in PATTERN_FLAGS or (a in DIR_FLAGS or al in DIR_FLAGS):
                skip_next = True
                continue
            if al.split("=", 1)[0] in PATTERN_FLAGS:
                noexpand.add(j)
                continue
            if a.startswith("-") or al in ("/s", "/e", "/mir"):
                continue
            if git_grep and al == "grep":
                continue
            if not pattern_skipped:
                pattern_skipped = True
                noexpand.add(j)
                continue
            operands.append(a)
        if rec and (name in CWD_DEFAULT or git_grep):
            has_operand = any(
                re.search(r"[/\\.*?~:]", o) or any(_exists(v) for c in seg_cwds for v in lex_forms(o, c))
                for o in operands
            )
            if not has_operand:
                entries += [(c, True) for c in seg_cwds]
        for j, t in enumerate(toks):
            aj = j - i - 1
            for w in word_forms(t):
                words.append(w)
                if w.startswith("-") and not re.search(r"[/\\]", w):
                    continue
                for c in seg_cwds:
                    entries += [(v, rec) for v in norm_all(w, c)]
                if aj not in noexpand and any(ch in w for ch in GLOB_CHARS + "{"):
                    pending.append((w, seg_cwds, rec))
        # posix reading too: backslash escapes and quotes as a POSIX shell does
        try:
            for w in shlex.split(seg, posix=True):
                if w and w not in words:
                    words.append(w)
                    for c in seg_cwds:
                        entries += [(v, rec) for v in norm_all(w, c)]
        except ValueError:
            pass
    entries += [(c, False) for c in all_cwds]

    if mode == "researcher":
        for p, _ in entries:
            if under(p, REPO) is not None:
                return REPO_WHY
        if re.search(r"d:/projects/acsvm(?!-research)\b|/d/projects/acsvm(?!-research)\b", low):
            return REPO_WHY
        return None
    if not guarded:
        return None

    def verdict(entries, words) -> str | None:
        if any(AMIGA_PROGRAM.match(w.lower().replace("\\", "/").rsplit("/", 1)[-1]) for w in words):
            return AMIGA_WHY
        for p, r in entries:
            why = path_why(mode, p, r)
            if why:
                return why
        names_research = names_lit or any(under(p, RESEARCH) is not None for p, _ in entries)
        if names_research and EXPANSION.search(low):
            return "a command in the research folder that builds words at run time ($, backticks, %VAR%)"
        if LINK.search(low) and any(related(p, RESEARCH) for p, _ in entries):
            return "a command that would make another name (link, junction, drive) for the research folder"
        # A wildcard word is checked by the names it stands for instead.
        if names_research and any(seg == "notes" or (not has_glob(seg) and matches_notes(seg))
                                  for w in words for seg in w.replace("\\", "/").split("/") if seg):
            return "a command in the research folder that names a notes folder"
        if mode == "spec-only" and any(under(c, TOPICS) is not None for c in all_cwds):
            return SPEC_RES_WHY
        return None

    why = verdict(entries, words)
    if why:
        return why
    # What wildcards stand for, checked as if spelled out.
    found: list[tuple[str, bool]] = []
    for w, cs, r in pending:
        for c in cs:
            found += [(f, r) for f in expand(w, c)]
    if not found:
        return None
    names = [f.rsplit("/", 1)[-1] for f, _ in found]
    return verdict(entries + found, words + names)


# --- tool inputs -----------------------------------------------------------

def tool_paths(tool: str, ti: dict, cwd: str) -> list[tuple[str, bool, bool]]:
    """(path, recursive, limited) triples. Grep searches its path
    recursively; Glob reaches only what its pattern names, recursively
    below a ** segment."""
    if tool == "Glob":
        pat = str(ti.get("pattern") or "")
        base = str(ti.get("path") or cwd)
        out: list[tuple[str, bool, bool]] = []
        for one in braces(pat):
            for full in lex_forms(one if re.match(r"^([a-zA-Z]:|/|\\\\)", one) else base.rstrip("/\\") + "/" + one, cwd):
                rx = glob_re(full)
                cands = [b + "/zz.md" for b in brief_dirs(full.split("*")[0])] + [BRIEFS + "/encounters.md"]
                limited = not any(rx.match(c) for c in cands)
                if "**" in full:
                    root = full.split("**")[0].rstrip("/")
                    out += [(root, True, limited), (full, False, limited)]
                else:
                    out.append((full, False, limited))
                    if has_glob(full):
                        out += [(f, False, limited) for f in expand(full, cwd)]
        return out
    raw = [ti[f] for f in PATH_FIELDS if isinstance(ti.get(f), str) and ti.get(f)]
    if tool == "Grep" and not ti.get("path"):
        raw.append(cwd)
    rec = tool == "Grep"
    out = []
    for r in raw:
        for v in norm_all(r, cwd):
            out.append((v, rec, rec and grep_limited(ti, v)))
    return out


def grep_limited(ti: dict, root: str) -> bool:
    """A Grep whose glob or file type keeps it off the .md briefs."""
    typ = str(ti.get("type") or "").lower()
    if typ and typ not in ("md", "markdown", "all", "txt", "text"):
        return True
    glob = str(ti.get("glob") or "")
    if not glob or glob.startswith("!"):
        return False
    rels = []
    for b in reaches_briefs(root):
        rel = under(b, root) or []
        rels.append("/".join(rel + ["zz.md"]))
    for alt in braces(glob):
        alt = alt.lower().replace("\\", "/")
        rx = glob_re(alt)
        if "/" in alt.strip("/"):
            for r in rels:
                parts = r.split("/")
                if any(rx.match("/".join(parts[k:])) for k in range(len(parts))):
                    return False
        elif rx.match("zz.md") or rx.match("encounters.md"):
            return False
    return True


def grep_glob_why(ti: dict, roots: list[str]) -> str | None:
    """Grep's glob filter, checked for the forbidden names."""
    glob = str(ti.get("glob") or "")
    if not glob:
        return None
    low = glob.lower().replace("\\", "/")
    if "advcnst" in re.sub(r"[^a-z0-9]", "", low):
        return ADV_WHY
    if MASTER.search(low):
        return MASTER_WHY
    for alt in braces(low):
        segs = [s for s in alt.split("/") if s]
        if segs and AMIGA_PROGRAM.match(segs[-1]):
            return AMIGA_WHY
        if any(related(r, RESEARCH) for r in roots) and any(s == "notes" for s in segs):
            return NOTES_WHY
    return None


def strings(x) -> list[str]:
    if isinstance(x, str):
        return [x]
    if isinstance(x, dict):
        return [s for v in x.values() for s in strings(v)]
    if isinstance(x, (list, tuple)):
        return [s for v in x for s in strings(v)]
    return []


def url_why(mode: str, url: str, cwd: str) -> str | None:
    """A URL: a file: URL is a path; any other is checked by its words."""
    if url.lower().startswith("file:"):
        return paths_why(mode, [(url, False)], cwd, "Read")
    low = unquote(url).lower().replace("\\", "/")
    squash = re.sub(r"[^a-z0-9]", "", low)
    if mode in ("implementer", "spec-only"):
        if "advcnst" in squash:
            return ADV_WHY
        if MASTER.search(low):
            return MASTER_WHY
        if "acsvmresearch" in squash and ("notes" in low or mode == "spec-only"):
            return NOTES_WHY
    return None


def paths_why(mode: str, raw: list[tuple[str, bool]], cwd: str, tool: str) -> str | None:
    for r, rec in raw:
        if not isinstance(r, str) or not r:
            continue
        for p in norm_all(r, cwd):
            if mode == "researcher":
                why = researcher_why(p, tool)
            else:
                why = path_why(mode, p, rec)
            if why:
                return why
    return None


def artifact_paths(ti: dict, cwd: str) -> list[tuple[str, bool]]:
    base = str(ti.get("root") or cwd)
    base = lex_forms(base, cwd)[0]
    out: list[tuple[str, bool]] = []
    for f in ("file_path", "root"):
        if isinstance(ti.get(f), str):
            out.append((ti[f], False))
    for p in ti.get("file_paths") or []:
        out.append((str(p), False))
    files = ti.get("files")
    srcs: list[str] = []
    if isinstance(files, dict):
        for k, v in files.items():
            if isinstance(v, str):
                srcs.append(v)
            elif isinstance(v, dict) and isinstance(v.get("from"), str):
                srcs.append(v["from"])
    elif isinstance(files, list):
        srcs += [str(v.get("path")) for v in files if isinstance(v, dict) and v.get("path")]
    for s in srcs:
        out += [(v, False) for v in lex_forms(s, base)]
    return out


def check(mode: str, data: dict) -> str | None:
    """The reason to deny the call, or None. Errors and overruns deny."""
    _deadline[0] = time.monotonic() + BUDGET_S
    try:
        return _check(mode, data)
    except Deny as e:
        return str(e.args[0])
    except Budget:
        return "the check ran out of time or names (a wildcard or folder too big to look through); name the files instead"
    except Exception as e:  # noqa: BLE001 -- a tripwire fails closed
        return f"the check failed ({type(e).__name__}), so the call is denied"
    finally:
        _deadline[0] = float("inf")


def _check(mode: str, data: dict) -> str | None:
    # Inside a subagent the payload names its type: the engine implementer
    # is held to spec-only by the project-wide hook too, not only by its
    # own frontmatter hook (which needs the workspace trusted).
    if mode == "implementer" and data.get("agent_type") in SPEC_ONLY_AGENTS:
        mode = "spec-only"
    tool = str(data.get("tool_name") or "")
    ti = data.get("tool_input") or {}
    if not isinstance(ti, dict):
        ti = {"value": ti}
    cwd = lex_forms(str(data.get("cwd") or os.getcwd()), "c:/")[0]

    if tool in SHELL_TOOLS:
        if isinstance(ti.get("cwd"), str) and ti["cwd"]:
            why = paths_why(mode, [(ti["cwd"], False)], cwd, tool)
            if why:
                return why
            if mode == "spec-only" and any(under(p, TOPICS) is not None for p in norm_all(ti["cwd"], cwd)):
                return SPEC_RES_WHY
            cwd = lex_forms(ti["cwd"], cwd)[0]
        why = shell_check(mode, str(ti.get("command") or ""), cwd)
        if why:
            return why
        ws = ti.get("ws")
        if isinstance(ws, dict) and isinstance(ws.get("url"), str):
            return url_why(mode, ws["url"], cwd)
        return None

    if tool in FILE_TOOLS:
        triples = tool_paths(tool, ti, cwd)
        if mode in ("implementer", "spec-only") and tool == "Grep":
            why = grep_glob_why(ti, [p for p, _, _ in triples])
            if why:
                return why
        if mode == "spec-only" and tool == "Glob" and any(not lim for p, _, lim in triples if has_glob(p)):
            return "the engine implementer's wildcard would reach the research briefs; name docs/rules/ or crates/"
        for p, rec, limited in triples:
            if mode == "researcher":
                why = researcher_why(p, tool)
            else:
                why = path_why(mode, p, rec, limited)
            if why:
                return why
        return None

    if tool == "mcp__terminal__open_terminal_tab":
        c = ti.get("cwd")
        if isinstance(c, str) and c:
            why = paths_why(mode, [(c, False)], cwd, tool)
            if why:
                return why
            if mode == "spec-only" and any(under(p, TOPICS) is not None for p in norm_all(c, cwd)):
                return SPEC_RES_WHY
        return None

    if tool == "Artifact" or tool == "ArtifactData":
        why = paths_why(mode, artifact_paths(ti, cwd), cwd, tool)
        if why:
            return why
        if isinstance(ti.get("url"), str) and ti["url"].lower().startswith("file:"):
            return url_why(mode, ti["url"], cwd)
        return None

    # Anything else the matcher sends (browser navigation, file uploads,
    # editor and file-manager hand-offs, computer use): every URL as a
    # URL, every other string as a shell command would be read.
    for s in strings(ti):
        if re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*://", s) and not re.match(r"^[a-zA-Z]:", s):
            why = url_why(mode, s, cwd)
        else:
            why = shell_check(mode, s, cwd)
        if why:
            return why
    return None


def main() -> int:
    mode = sys.argv[1] if len(sys.argv) > 1 else "implementer"
    try:
        data = json.loads(sys.stdin.buffer.read().decode("utf-8", errors="replace"))
        why = check(mode, data) if isinstance(data, dict) else "the hook payload is not an object"
    except Exception as e:  # noqa: BLE001 -- a tripwire fails closed
        why = f"the hook could not read its payload ({type(e).__name__})"
    if not why:
        return 0
    reason = (
        f"BLOCKED by the clean-room hook ({mode}): {why}. "
        "See docs/research/README.md sections 4 and 7. Do not work around this; "
        "if the task needs it, stop and report to the maintainer."
    )
    print(json.dumps({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": reason,
    }}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
