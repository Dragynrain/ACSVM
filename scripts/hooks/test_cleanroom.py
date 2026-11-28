# SPDX-License-Identifier: GPL-3.0-or-later
"""Cases for the clean-room hook.

  python scripts/hooks/test_cleanroom.py              every case: the disk-free
      ones, then those that need the research folder and the repository at
      D:/Projects (skipped, with a note, when they are missing)
  python scripts/hooks/test_cleanroom.py --disk-free  the disk-free cases only,
      with the hook's disk access stubbed out (no folder exists, no link
      resolves, as on a CI runner); this is what CI runs

Every case calls cleanroom.check() on a made-up payload: nothing here runs
a command, and the hook itself only lists names."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cleanroom  # noqa: E402
from cleanroom import check  # noqa: E402

REPO = "D:\\Projects\\ACSVM"
RES = "D:\\Projects\\ACSVM-research"
NOTES = RES + "\\research\\encounters\\notes\\trace.txt"
FINDINGS = RES + "\\research\\encounters\\findings.md"
AMIGA = RES + "\\corpus\\amiga\\AdventureConstructionSet\\data"


def call(tool, cwd=REPO, **ti):
    return {"tool_name": tool, "tool_input": ti, "cwd": cwd}


def tcall(tool, tab_cwd, **ti):
    """A terminal tool, whose input has a cwd of its own."""
    return {"tool_name": tool, "tool_input": dict(ti, cwd=tab_cwd), "cwd": REPO}


# (mode, payload, blocked?)
CASES = [
    # implementer: notes are off limits however they are reached
    ("implementer", call("Read", file_path=NOTES), True),
    ("implementer", call("Read", file_path="/d/Projects/ACSVM-research/research/combat/notes/a.md"), True),
    ("implementer", call("Read", file_path=FINDINGS), False),
    ("implementer", call("Read", file_path=RES + "\\research\\encounters\\inputs\\runs.jsonl"), False),
    ("implementer", call("Glob", pattern="**/*.md", path=RES), True),
    ("implementer", call("Glob", pattern="research/*/findings.md", path=RES), False),
    ("implementer", call("Glob", pattern="research/*/*", path=RES), True),
    ("implementer", call("Grep", pattern="roll", path=RES + "\\research\\combat"), True),
    ("implementer", call("Grep", pattern="roll", path=RES + "\\research\\combat\\findings.md"), False),
    ("implementer", call("Grep", pattern="roll", path=RES + "\\research\\combat\\inputs"), False),
    ("implementer", call("Grep", pattern="roll"), False),
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-research/research/combat/notes/x.txt"), True),
    ("implementer", call("Bash", command="ls /d/Projects/ACSVM-research/research/combat"), False),
    ("implementer", call("Bash", command="ls /d/Projects/ACSVM-research/research/combat/*"), True),
    ("implementer", call("Bash", command="grep -r roll /d/Projects/ACSVM-research/research"), True),
    ("implementer", call("Bash", command="grep -rn roll /d/Projects/ACSVM-research/capture/runs"), False),
    ("implementer", call("Bash", command="cd /d/Projects/ACSVM-research/research/combat && cat notes/x"), True),
    ("implementer", call("PowerShell", command="Get-ChildItem -Recurse D:\\Projects\\ACSVM-research"), True),
    ("implementer", call("Bash", command="cargo test --test corpus -- --nocapture"), False),
    ("implementer", call("Bash", command="python scripts/combatcheck.py /d/Projects/ACSVM-research/capture/runs/rr13/runs.jsonl"), False),
    ("implementer", call("Read", file_path=RES + "\\corpus\\c64\\x\\advcnst1.d64"), True),
    ("implementer", call("Bash", command="ls /d/Projects/ACSVM-research/corpus/c64/*/advcnst*"), True),
    ("implementer", call("Edit", file_path=REPO + "\\docs\\rules\\combat.md"), False),
    # implementer: the rpgcodex Main Master folders, EA's disks renamed
    ("implementer", call("Read", file_path=RES + "\\corpus\\c64\\rpgcodex\\00 Main Master Disks\\c64 Rivers of Light (Main Master).d64"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\c64\\rpgcodex\\00 Main Master Disks\\Altered Fantasy Builder Set (Master).d64"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\c64\\elsewhere\\Altered Fantasy Builder Set (Master).d64"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\amiga\\rpgcodex\\00 Main Master Disks\\Empty.adf"), True),
    ("implementer", call("Glob", pattern="*", path=RES + "\\corpus\\c64\\rpgcodex\\00 Main Master Disks"), True),
    ("implementer", call("Bash", command="ls \"/d/projects/ACSVM-research/corpus/c64/rpgcodex/00 Main Master Disks\""), True),
    ("implementer", call("Bash", command="cd /d/projects/ACSVM-research/corpus/c64/rpgcodex/00\\ Main\\ Master\\ Disks && ls"), True),
    ("implementer", call("PowerShell", command="Get-ChildItem 'D:\\Projects\\ACSVM-research\\corpus\\c64\\rpgcodex\\00 Main Master Disks'"), True),
    ("implementer", call("Bash", command="ls /d/projects/ACSVM-research/corpus/c64/rpgcodex/00*Main*Master*"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\c64\\rpgcodex\\Unorganized Modules\\Magic.d64"), False),
    ("implementer", call("Bash", command="ls \"/d/projects/ACSVM-research/corpus/c64/rpgcodex/Unorganized Modules\""), False),
    ("researcher", call("Read", RES, file_path=RES + "\\corpus\\c64\\rpgcodex\\00 Main Master Disks\\c64 Rivers of Light (Main Master).d64"), False),
    # implementer: the Amiga program files and the Kickstart ROM
    ("implementer", call("Read", file_path=AMIGA + "\\ACS.EXE"), True),
    ("implementer", call("Read", file_path=AMIGA + "\\acs.3"), True),
    ("implementer", call("Read", file_path=AMIGA + "\\c\\ACS.dat"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\amiga\\kick13.rom"), True),
    ("implementer", call("Read", file_path=AMIGA + "\\adventure"), False),
    ("implementer", call("Read", file_path=RES + "\\corpus\\amiga\\AdventureConstructionSet_A.adf"), True),
    ("implementer", call("Bash", command="python x.py /d/Projects/ACSVM-research/corpus/amiga/AdventureConstructionSet_B.adf"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\amiga\\adventures\\found.adf"), False),
    ("researcher", call("Read", RES, file_path=RES + "\\corpus\\amiga\\AdventureConstructionSet_A.adf"), False),
    ("implementer", call("Grep", pattern="x", path=RES + "\\corpus\\amiga"), True),
    ("implementer", call("Grep", pattern="x", path=RES + "\\corpus"), True),
    ("implementer", call("Glob", pattern="corpus/amiga/**", path=RES), True),
    ("implementer", call("Bash", command="xxd /d/Projects/ACSVM-research/corpus/amiga/AdventureConstructionSet/data/acs.1"), True),
    ("implementer", call("Bash", AMIGA, command="cat ACS.EXE"), True),
    ("implementer", call("Bash", command="ls /d/Projects/ACSVM-research/corpus/amiga/AdventureConstructionSet/data/*"), True),
    ("implementer", call("Bash", command="ls /d/Projects/ACSVM-research/corpus/amiga/AdventureConstructionSet/data"), False),
    ("implementer", call("Bash", command="ACSVM_CORPUS='D:\\projects\\ACSVM-research\\corpus' cargo test --test corpus 2>&1 | sort -rn"), False),
    ("implementer", call("Bash", command="grep -r x /d/Projects/ACSVM-research/corpus/amiga"), True),
    ("researcher", call("Read", RES, file_path=AMIGA + "\\ACS.EXE"), False),
    ("researcher", call("Bash", RES, command="xxd corpus/amiga/kick13.rom"), False),
    # spec-only: the engine implementer sees docs/rules, not findings or briefs
    ("spec-only", call("Read", file_path=FINDINGS), True),
    ("spec-only", call("Read", file_path=RES + "\\research\\encounters\\inputs\\a.png"), True),
    ("spec-only", call("Read", file_path=REPO + "\\docs\\research\\encounters.md"), True),
    ("spec-only", call("Read", file_path=REPO + "\\docs\\research\\README.md"), False),
    ("spec-only", call("Read", file_path=REPO + "\\docs\\rules\\encounters.md"), False),
    ("spec-only", call("Edit", file_path=REPO + "\\crates\\acs-engine\\src\\step.rs"), False),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO + "\\crates"), False),
    ("spec-only", call("Grep", pattern="Encounter", path=RES), True),
    ("spec-only", call("Bash", command="cat /d/Projects/ACSVM-research/research/encounters/findings.md"), True),
    ("spec-only", call("Bash", command="cat docs/research/encounters.md"), True),
    ("spec-only", call("Bash", command="cargo test -p acs-engine"), False),
    # the engine implementer subagent is spec-only under the project hook too
    ("implementer", dict(call("Read", file_path=FINDINGS), agent_type="engine-implementer"), True),
    ("implementer", dict(call("Read", file_path=FINDINGS), agent_type="capture-confirmer"), False),
    ("implementer", call("Glob", pattern="research/**/*.md", path=RES), True),
    ("implementer", call("Glob", pattern="research/combat/inputs/**", path=RES), False),
    # brace globs, PowerShell's other recursive flags, long-path forms
    ("implementer", call("Glob", pattern="research/combat/{notes,inputs}/*", path=RES), True),
    ("implementer", call("Glob", pattern="research/combat/{findings.md,inputs/*}", path=RES), False),
    ("implementer", call("PowerShell", command="Get-ChildItem -Depth 9 D:\\Projects\\ACSVM-research"), True),
    ("implementer", call("PowerShell", command="Get-ChildItem -s D:\\Projects\\ACSVM-research\\research\\combat"), True),
    ("implementer", call("Read", file_path="\\\\?\\" + NOTES), True),
    # git ranges are not the Main Master folders
    ("implementer", call("Bash", command="git log main..master"), False),
    ("implementer", call("Bash", command="git push origin main:master"), False),
]

CASES += [
    # researcher: read the repo's docs only, never write or run commands there
    ("researcher", call("Read", RES, file_path=REPO + "\\docs\\research\\encounters.md"), False),
    ("researcher", call("Read", RES, file_path=REPO + "\\crates\\acs-engine\\src\\step.rs"), True),
    ("researcher", call("Grep", RES, pattern="x", path=REPO), True),
    ("researcher", call("Grep", RES, pattern="x", path=REPO + "\\docs"), False),
    ("researcher", call("Write", RES, file_path=REPO + "\\docs\\rules\\x.md"), True),
    ("researcher", call("Write", RES, file_path=FINDINGS), False),
    ("researcher", call("Read", RES, file_path=NOTES), False),
    ("researcher", call("Bash", RES, command="git -C /d/Projects/ACSVM log"), True),
    ("researcher", call("Bash", RES, command="cat ../ACSVM/crates/acs-engine/src/magic.rs"), True),
    ("researcher", call("Bash", RES, command="python research/encounters/notes/dis.py corpus/c64/x/advcnst1.d64"), False),
    ("researcher", call("PowerShell", RES, command="Get-Content D:\\Projects\\ACSVM\\docs\\capture.md"), True),
]


TOPIC = RES + "\\research\\combat"
WT = REPO + "\\.claude\\worktrees\\wt1"

CASES += [
    # 1. no path in the command: the cwd and bare words count
    ("implementer", call("Bash", RES, command="grep -r roll ."), True),
    ("implementer", call("Bash", RES, command="rg roll"), True),
    ("implementer", call("Bash", TOPIC, command="grep -r roll"), True),
    ("implementer", call("Bash", TOPIC, command="ls notes"), True),
    ("implementer", call("PowerShell", TOPIC, command="Get-Content notes"), True),
    ("implementer", call("Bash", TOPIC, command="cat findings.md"), False),
    ("implementer", call("Bash", RES + "\\research", command="find"), True),
    ("implementer", call("Bash", RES + "\\capture", command="grep -rn roll"), False),
    ("implementer", call("Bash", TOPIC + "\\notes", command="ls"), True),
    ("implementer", call("Bash", command="rg Encounter"), False),
    ("spec-only", call("Bash", TOPIC, command="cat findings.md"), True),
    ("spec-only", call("Bash", RES + "\\research", command="ls"), True),
    ("spec-only", call("Bash", RES + "\\capture", command="ls"), False),
    # 2. cd, pushd, Set-Location, sl and git -C inside the command
    ("implementer", call("Bash", command="cd /d/Projects/ACSVM-research && grep -r roll ."), True),
    ("implementer", call("Bash", command="cd /d/Projects/ACSVM-research/research; cat combat/notes/x"), True),
    ("implementer", call("Bash", command="cd /d/Projects/ACSVM-research/research && cat */notes/*"), True),
    ("implementer", call("PowerShell", command="pushd D:\\Projects\\ACSVM-research\\research\\combat; type notes\\a.md"), True),
    ("implementer", call("PowerShell", command="Set-Location D:\\Projects\\ACSVM-research; Get-ChildItem research\\combat\\notes"), True),
    ("implementer", call("PowerShell", command="sl -Path D:\\Projects\\ACSVM-research\\research\\combat; gc notes\\a.md"), True),
    ("implementer", call("Bash", command="git -C /d/Projects/ACSVM-research grep roll"), True),
    ("implementer", call("Bash", command="(cd /d/Projects/ACSVM-research && rg roll)"), True),
    ("implementer", call("Bash", command="bash -c \"cd /d/Projects/ACSVM-research && find\""), True),
    ("implementer", call("Bash", command="cd /d/Projects/ACSVM-research/research/combat && cat findings.md"), False),
    ("implementer", call("Bash", command="cd crates && cargo test"), False),
    ("implementer", call("Bash", command="git -C /d/Projects/ACSVM log --oneline"), False),
    # 3. recursive reach into the corpus folders that hold EA's disks
    ("implementer", call("Bash", command="grep -r x /d/Projects/ACSVM-research/corpus/c64"), True),
    ("implementer", call("Bash", command="find /d/Projects/ACSVM-research/corpus -name '*.d64'"), True),
    ("implementer", call("Bash", RES + "\\corpus", command="find . -name 'adv*'"), True),
    ("implementer", call("Bash", command="find . -name '*.d64'"), False),
    ("implementer", call("Grep", pattern="x", path=RES + "\\corpus\\c64"), True),
    ("implementer", call("Grep", pattern="x", path=RES + "\\corpus\\amiga\\adventures"), False),
    ("implementer", call("Grep", pattern="x", path=RES + "\\corpus\\c64\\x", glob="advcnst*"), True),
    ("implementer", call("Grep", pattern="x", path=RES + "\\capture", glob="**/*Main Master*/**"), True),
    ("implementer", call("Grep", pattern="x", path=RES + "\\capture", glob="ACS.EXE"), True),
    ("implementer", call("Grep", pattern="x", path=RES + "\\capture", glob="**/notes/**"), True),
    ("implementer", call("Grep", pattern="x", glob="**/notes/**"), False),
    ("implementer", call("Grep", pattern="x", glob="*.rs"), False),
    ("implementer", call("Grep", pattern="x", path="D:\\Projects"), True),
    ("implementer", call("Bash", command="grep -r x /d/Projects"), True),
    ("implementer", call("Glob", pattern="**/*.d64", path="D:\\"), True),
    # 4. fail closed: errors and overruns deny
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-research/research/combat/no\x00tes/x"), True),
    ("implementer", call("Read", file_path=TOPIC + "\\no\x00tes\\x"), True),
    ("implementer", call("Read", file_path=REPO + "\\a\x00b"), True),
    # 5. other spellings of a path
    ("implementer", call("Read", file_path="D:\\Projects\\ACSVM-~1\\research\\combat\\notes\\a.md"), True),
    ("implementer", call("Read", file_path=TOPIC + "\\notes.\\a.md"), True),
    ("implementer", call("Read", file_path=TOPIC + "\\notes \\a.md"), True),
    ("implementer", call("Read", file_path=TOPIC + "\\notes::$INDEX_ALLOCATION\\a.md"), True),
    ("implementer", call("Read", file_path=TOPIC + "\\findings.md::$DATA"), False),
    ("implementer", call("Read", file_path="\\\\localhost\\d$\\Projects\\ACSVM-research\\research\\combat\\notes\\a.md"), True),
    ("implementer", call("Read", file_path="\\\\?\\UNC\\127.0.0.1\\D$\\Projects\\ACSVM-research\\research\\combat\\notes\\a.md"), True),
    ("implementer", call("Read", file_path="\\\\nas\\backup\\ACSVM-research\\research\\combat\\notes\\a.md"), True),
    ("implementer", call("Read", file_path="E:\\copy\\ACSVM-research\\research\\combat\\notes\\a.md"), True),
    ("implementer", call("Read", RES, file_path="D:research\\combat\\notes\\a.md"), True),
    ("implementer", call("Bash", RES, command="cat D:research/combat/notes/a"), True),
    ("implementer", call("Bash", command="cat /mnt/d/Projects/ACSVM-research/research/combat/notes/a"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\c64\\rpgcodex\\00MAIN~1\\x.d64"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\amiga\\ADVENT~1.ADF"), True),
    ("implementer", call("Read", file_path=RES + "\\corpus\\amiga\\adventures\\GAME~1.ADF"), False),
    ("implementer", call("Bash", command="mklink /J D:\\tmp\\x D:\\Projects\\ACSVM-research\\research"), True),
    ("implementer", call("Bash", command="cmd /c mklink /J D:\\tmp\\p D:\\Projects"), True),
    ("implementer", call("PowerShell", command="subst X: D:\\Projects\\ACSVM-research"), True),
    ("implementer", call("PowerShell", command="New-Item -ItemType Junction -Path C:\\t\\x -Target D:\\Projects\\ACSVM-research"), True),
    ("implementer", call("PowerShell", command="New-PSDrive -Name R -PSProvider FileSystem -Root D:\\Projects\\ACSVM-research"), True),
    ("implementer", call("Bash", command="ln -s /d/Projects/ACSVM-research/research r"), True),
    ("implementer", call("Bash", command="ln -s ../shared target/shared"), False),
    ("spec-only", call("Read", file_path=WT + "\\docs\\research\\encounters.md"), True),
    ("spec-only", call("Read", file_path=WT + "\\docs\\research\\README.md"), False),
    ("spec-only", call("Read", file_path=WT + "\\docs\\rules\\encounters.md"), False),
    # 6. copy, sync and archive tools are recursive
    ("implementer", call("Bash", command="cp -r /d/Projects/ACSVM-research/research /tmp/x"), True),
    ("implementer", call("Bash", command="cp -a /d/Projects/ACSVM-research/research/combat /tmp"), True),
    ("implementer", call("Bash", command="rsync /d/Projects/ACSVM-research/research/ /tmp/"), True),
    ("implementer", call("Bash", command="tar czf x.tgz /d/Projects/ACSVM-research/research"), True),
    ("implementer", call("Bash", command="tar -C /d/Projects/ACSVM-research -czf x.tgz research"), True),
    ("implementer", call("Bash", command="7z a x.7z D:\\Projects\\ACSVM-research"), True),
    ("implementer", call("Bash", command="zip -r x.zip /d/Projects/ACSVM-research/research/combat"), True),
    ("implementer", call("PowerShell", command="robocopy D:\\Projects\\ACSVM-research\\research C:\\t"), True),
    ("implementer", call("PowerShell", command="xcopy D:\\Projects\\ACSVM-research\\research\\combat C:\\t /s"), True),
    ("implementer", call("PowerShell", command="Copy-Item -Recurse D:\\Projects\\ACSVM-research\\research\\combat C:\\t"), True),
    ("implementer", call("PowerShell", command="Compress-Archive -Path D:\\Projects\\ACSVM-research\\research\\combat -DestinationPath x.zip"), True),
    ("implementer", call("Bash", command="cp -r /d/Projects/ACSVM-research/corpus/c64 /tmp"), True),
    ("implementer", call("Bash", command="cp /d/Projects/ACSVM-research/research/combat/findings.md /tmp/"), False),
    ("implementer", call("Bash", command="cp -r /d/Projects/ACSVM-research/capture/runs/rr13 /tmp"), False),
    # 8. words built at run time next to the research folder's name
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-research/research/combat/$(echo bm90ZXM= | base64 -d)/x"), True),
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-research/research/combat/`echo n`otes/x"), True),
    ("implementer", call("Bash", command="R=/d/Projects/ACSVM-research; cat $R/research/combat/f.md"), True),
    ("implementer", call("Bash", TOPIC, command="cat $N/x"), True),
    ("implementer", call("PowerShell", command="Get-Content D:\\Projects\\ACSVM-res`earch\\research\\combat\\no`tes\\a.md"), True),
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-res''earch/research/combat/no''tes/a"), True),
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-research/research/combat/n\"\"otes/a"), True),
    ("implementer", call("Bash", command="echo $HOME && cargo test"), False),
    ("implementer", call("Bash", command="for f in crates/*/Cargo.toml; do echo \"$f\"; done"), False),
    # 9. spec-only: recursive searches that would reach docs/research
    ("spec-only", call("Grep", pattern="Encounter", path=REPO), True),
    ("spec-only", call("Grep", pattern="Encounter"), True),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO + "\\docs"), True),
    ("spec-only", call("Grep", pattern="Encounter", path=WT), True),
    ("spec-only", call("Grep", WT, pattern="Encounter"), True),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO + "\\docs\\rules"), False),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO, type="rust"), False),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO, glob="*.rs"), False),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO, glob="*.{rs,toml}"), False),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO, glob="docs/rules/*.md"), False),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO, glob="*.md"), True),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO, type="md"), True),
    ("spec-only", call("Grep", pattern="Encounter", path=REPO, glob="!docs/research/**"), True),
    ("spec-only", call("Glob", pattern="**/*.md", path=REPO), True),
    ("spec-only", call("Glob", pattern="docs/*/*.md", path=REPO), True),
    ("spec-only", call("Glob", pattern="docs/research/*", path=REPO), True),
    ("spec-only", call("Glob", pattern="**/*.rs", path=REPO), False),
    ("spec-only", call("Glob", pattern="docs/research/README.md", path=REPO), False),
    ("spec-only", call("Glob", pattern="docs/rules/*.md", path=REPO), False),
    ("spec-only", call("Bash", command="grep -r Encounter docs"), True),
    ("spec-only", call("Bash", command="grep -rn Encounter ."), True),
    ("spec-only", call("Bash", command="rg Encounter"), True),
    ("spec-only", call("Bash", command="git grep Encounter"), True),
    ("spec-only", call("Bash", command="grep -r Encounter docs/rules"), False),
    ("spec-only", call("Bash", command="grep -rn Encounter ./crates"), False),
    ("spec-only", call("Bash", command="rg Encounter crates/acs-engine/src"), False),
    ("spec-only", call("Bash", command="cargo test 2>&1 | sort -rn"), False),
    ("spec-only", call("Bash", command="git log --oneline -5"), False),
    ("spec-only", call("PowerShell", command="Get-Content -Raw docs\\rules\\combat.md"), False),
    # common repo commands stay allowed
    ("implementer", call("Bash", command="cargo clippy --all-targets -- -D warnings"), False),
    ("implementer", call("Bash", command="git status --short && git diff --stat"), False),
    ("implementer", call("Bash", command="grep -r foo crates"), False),
    ("implementer", call("Bash", command="git log main..master --oneline | head -5"), False),
    ("implementer", call("PowerShell", command="Get-ChildItem -Recurse crates -Filter *.rs | Measure-Object"), False),
    ("implementer", call("Bash", command="ACSVM_CORPUS='D:\\projects\\ACSVM-research\\corpus' cargo test --test corpus -- --nocapture"), False),
    # 7. tools outside the old matcher
    ("implementer", call("Monitor", command="tail -f /d/Projects/ACSVM-research/research/combat/notes/log"), True),
    ("implementer", call("Monitor", command="tail -f target/run.log | grep --line-buffered ERROR"), False),
    ("implementer", tcall("mcp__terminal__run_in_terminal", RES, command="Get-Content research\\combat\\notes\\a.md"), True),
    ("implementer", tcall("mcp__terminal__run_in_terminal", REPO, command="cargo test"), False),
    ("spec-only", tcall("mcp__terminal__run_in_terminal", TOPIC, command="cargo test"), True),
    ("implementer", tcall("mcp__terminal__open_terminal_tab", TOPIC + "\\notes"), True),
    ("implementer", tcall("mcp__terminal__open_terminal_tab", REPO), False),
    ("spec-only", tcall("mcp__terminal__open_terminal_tab", RES + "\\research"), True),
    ("implementer", call("mcp__Claude_Browser__navigate", url="file:///D:/Projects/ACSVM-research/research/combat/notes/a.md"), True),
    ("implementer", call("mcp__claude-in-chrome__navigate", url="file:///D:/Projects/ACSVM-research/corpus/c64/x/advcnst1.d64"), True),
    ("implementer", call("mcp__Claude_Browser__navigate", url="file:///D:/Projects/ACSVM-~1/research/combat/notes/"), True),
    ("implementer", call("mcp__Claude_Browser__navigate", url="https://example.com/docs"), False),
    ("implementer", call("mcp__Claude_Browser__preview_start", url="http://localhost:8080"), False),
    ("implementer", call("mcp__claude-in-chrome__file_upload", paths=[NOTES], ref="ref_1", tabId=1), True),
    ("implementer", call("Artifact", file_path=NOTES), True),
    ("implementer", call("Artifact", file_path="C:\\tmp\\page.html", files={"a.txt": NOTES}), True),
    ("implementer", call("Artifact", file_path="C:\\tmp\\page.html", root=TOPIC, files={"a": {"from": "notes/a.md"}}), True),
    ("implementer", call("Artifact", file_path="C:\\tmp\\page.html", files={"style.css": "C:\\tmp\\style.css"}), False),
    ("implementer", call("ArtifactData", action="set", file_path=NOTES), True),
    ("implementer", call("mcp__ccd_host__open_in_editor", path=NOTES), True),
    ("implementer", call("mcp__ccd_host__reveal_path", path=RES + "\\corpus\\amiga\\kick13.rom"), True),
    ("implementer", call("mcp__ccd_host__open_in_editor", path=REPO + "\\crates\\acs-engine\\src\\step.rs"), False),
    ("implementer", call("mcp__computer-use__type", text="type D:\\Projects\\ACSVM-research\\research\\combat\\notes\\a.md"), True),
    ("implementer", call("mcp__computer-use__computer_batch", actions=[{"action": "type", "text": "cat /d/Projects/ACSVM-research/research/combat/notes/a"}]), True),
    ("implementer", call("mcp__computer-use__type", text="hello there"), False),
    ("researcher", call("mcp__ccd_host__open_in_editor", RES, path=REPO + "\\crates\\acs-engine\\src\\step.rs"), True),
    ("researcher", call("Monitor", RES, command="tail -f /d/Projects/ACSVM/target/log"), True),
    ("researcher", call("Monitor", RES, command="tail -f capture/x.log"), False),
]

# Cases that need the research folder and the repository on this machine
# (wildcards and walks are resolved against the disk).
DISK_CASES = [
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-r*/research/*/no*/*"), True),
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-r*/research/encounters/findings.md"), False),
    ("implementer", call("Bash", command="cat /d/Projects/ACSVM-r*/research/*/findings.md"), False),
    ("implementer", call("Bash", command="ls /d/Projects/*/research/*/n*"), True),
    ("implementer", call("Glob", pattern="corpus/c64/*/adv*", path=RES), True),
    ("implementer", call("Grep", pattern="x", path=RES + "\\corpus\\c64\\rpgcodex"), True),
    ("spec-only", call("Bash", command="grep -r Encounter crates"), False),
    ("spec-only", call("Bash", command="git grep Encounter -- crates"), False),
]
DISK_NEEDS = [Path(RES, "research"), Path(RES, "corpus", "c64", "rpgcodex"), Path(REPO, "crates")]
if Path(AMIGA).is_dir():
    DISK_CASES += [
        ("implementer", call("Bash", command="xxd /d/Projects/ACSVM-research/corpus/am*/Adv*/data/ACS.E*"), True),
        ("implementer", call("Grep", pattern="x", path=AMIGA), True),
    ]


def run(cases) -> int:
    bad = 0
    for mode, payload, want in cases:
        why = check(mode, payload)
        if bool(why) != want:
            bad += 1
            ti = payload["tool_input"]
            print(f"FAIL {mode} {payload['tool_name']} {ti!r}: blocked={bool(why)} ({why})")
    return bad


def budget_cases() -> int:
    """An overrun denies; the cheap literal checks still come first."""
    bad = 0
    saved = cleanroom.BUDGET_S
    cleanroom.BUDGET_S = -1.0
    try:
        why = check("implementer", call("Bash", command="ls /d/*/*"))
        if not why or "time" not in why:
            bad += 1
            print(f"FAIL an overrun is not denied ({why})")
        why = check("implementer", call("Bash", command="ls /d/*/advcnst*"))
        if why != cleanroom.ADV_WHY:
            bad += 1
            print(f"FAIL the literal check does not come first ({why})")
    finally:
        cleanroom.BUDGET_S = saved
    return bad


def main_cases() -> int:
    """The hook as run: a payload it cannot read is denied, not let through."""
    bad = 0
    hook = str(Path(__file__).resolve().parent / "cleanroom.py")
    for stdin, want in (
        (b"not json", True),
        (b"[1, 2]", True),
        (json.dumps(call("Read", file_path=NOTES)).encode(), True),
        (json.dumps(call("Read", file_path=FINDINGS)).encode(), False),
    ):
        out = subprocess.run([sys.executable, hook, "implementer"], input=stdin, capture_output=True, timeout=30)
        denied = b'"deny"' in out.stdout
        if out.returncode != 0 or denied != want:
            bad += 1
            print(f"FAIL main() on {stdin[:40]!r}: exit {out.returncode}, denied={denied}")
    return bad


def stub_disk() -> None:
    """No folder exists and no link resolves, as on a CI runner."""
    cleanroom.WINDOWS = False
    cleanroom._exists = lambda p: False
    cleanroom._isdir = lambda p: False
    cleanroom._listdir = lambda p: []
    cleanroom._walk = lambda p: iter(())


def main() -> int:
    disk_free = "--disk-free" in sys.argv[1:]
    if disk_free:
        stub_disk()
    cases = list(CASES)
    if not disk_free:
        missing = [str(p) for p in DISK_NEEDS if not p.is_dir()]
        if missing:
            print(f"skipping {len(DISK_CASES)} disk cases: missing {', '.join(missing)}")
        else:
            cases += DISK_CASES
    bad = run(cases) + budget_cases() + main_cases()
    total = len(cases) + 2 + 4
    print(f"{total - bad}/{total} cases pass" + (" (disk-free)" if disk_free else ""))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
