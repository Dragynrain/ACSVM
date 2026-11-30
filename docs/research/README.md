# Clean-room research

How the project learns rules from the original program's code without
the people who implement those rules ever seeing that code. The policy
is CONTRIBUTING.md section 3; this is the working process, first run in
November 2026 (`random-rolls.md`). Licensed CC BY 4.0.

## 1. Roles

- **Implementer.** Builds the engine, the capture harness and the rules
  specs, from the manual, the data, captures and research findings.
  Never reads the original program's code. Every session working in
  this repository is an implementer.
- **Researcher.** Reads, disassembles and traces the original program
  and reports what it does in plain language. Works only in the research
  folder (`D:\projects\ACSVM-research`), never in this repository, and
  never implements the rules it reports. An AI researcher is a separate,
  fresh Claude session started in the research folder (so it loads no
  project instructions, memory or engine context), used for nothing else,
  or a `researcher` subagent of the research orchestrator (section 7),
  which starts with a fresh context and no project instructions.
- **Maintainer.** Starts each research pass and authorizes the
  researcher to read the program for it, reviews the findings, and
  decides what goes into the specs.

One person or session never holds both the implementer and researcher
roles for the same rule. A session that has read the program's code for
one rule is a researcher from then on.

## 2. When to research and when to capture

Capture (`docs/capture.md`) is cheaper and comes first. Research is for
what capture can't settle:

| Situation | Use |
| --- | --- |
| Deterministic and visible on screen (movement, weight, costs in steps) | Capture: one run shows it |
| Random, and statistics can't separate the candidate rules (60 runs a point gives about ±10 points) | Research the rule, then confirm it exactly by capture |
| The harness needs a hidden value it can't see (the random state, a stat not on any screen) | Research its address, for the harness only |
| Edge cases capture can't reach (clamps, rounding, overflow, rare branches) | Research, then a targeted capture |
| Deterministic and visible, but the rule depends on many cases at once (goal choice, path tie-breaks, turn scheduling across places) | Capture a few cases first; if they don't fit a simple rule, research the rule from the cases seen, then confirm it with a few targeted captures |
| The manual or the data already says it | Neither: cite it |

The cast chance is the worked example. The statistical fit was within 10
points everywhere the grids looked, and it was still the wrong rule: the
program never goes above 90% or below 14%.

**When to stop capturing.** Hand a question to research when a capture
series has run two rounds of cases without converging on a rule (each
new case needs a new hypothesis), when the rule needs more than about a
dozen hand-built scenarios to pin down, or when the candidate rules
differ only in cases the harness can't set up. The healing rate
(magic 5.3) and players in different places (creatures 2.3) went that
way: a few captures each showed behaviour no simple rule fits.

**What a pass needs.** The cheapest input is a snapshot taken just
before the behaviour (`acs-capture snap`, capture.md 10.11), with the
captured runs it must explain. The first pass found the generator in a
few hours from such a snapshot; without one, much of a pass goes on
getting the program to the right moment.

## 3. The loop

1. **Brief** (implementer). Write `docs/research/NAME.md` from the
   template below: the questions in rule terms, what is already captured
   to check against, and what is out of scope. Put copies of the inputs
   (snapshots, scenario disks, captured runs) in
   `ACSVM-research/research/NAME/inputs/`. Snapshots taken just before
   the behaviour in question save the researcher the most time.
2. **Research pass** (researcher). The maintainer starts a fresh session
   in the research folder with the prompt template below and a time box.
   Private notes, scripts and disassembly go in
   `ACSVM-research/research/NAME/notes/`. The only hand-off is
   `ACSVM-research/research/NAME/findings.md`.
3. **Review** (implementer and maintainer). Read `findings.md` and only
   that file. Check it is plain language: no code, pseudo-code,
   disassembly, opcodes or byte listings. Arithmetic in words and the
   addresses the brief asked for are fine. Anything else goes back to
   the researcher.
4. **Confirm by capture** (implementer). A finding is a hypothesis until
   the original, run as a black box, agrees with it. Where the finding
   gives a hidden state's address, set the state and check outcomes
   exactly (capture.md 10.9: all 256 random states before a cast). Record
   the experiment in capture.md and any address in its section 9, with
   the researcher as the source.
5. **Spec** (implementer). Write the rule into `docs/rules/`, tagged
   **[research]** (with the date and the brief) and **[capture]** for
   the confirmation. A finding not yet confirmed is tagged
   "[research, unconfirmed]" and the engine's choice says so.
6. **Engine** (implementer). Implement from the spec, never from the
   findings file, with tests on the rule's edge cases.
7. **Close the pass.** Summarize the findings, in plain language, under
   "Findings" in the brief, with what was confirmed and what is open.
   Plan the next pass there too.
8. **A further pass** on the same brief starts again at step 1: a new
   "Pass N" section in the brief with its numbered questions, what is
   already captured to check against and its inputs table, and the new
   inputs copied into `inputs/passN/`. A wish list under "Findings" is not
   a brief: a researcher started without the section and the inputs has
   nothing new to work from, and should stop and ask (as one did,
   2026-11-13).

## 4. Isolation rules

1. Implementer sessions never open, list or search
   `ACSVM-research/research/*/notes/`.
2. The researcher never writes to this repository, never commits, and
   reads the repository only for what the brief points at (the brief,
   the specs it names, capture.md).
3. Findings carry rules and the addresses of hidden state, never the
   program's code in any form. Addresses are for the harness only; the
   engine never depends on one.
4. The researcher may read the program disks (`advcnst*.d64`), memory
   dumps and snapshots for the pass the maintainer authorized, in the
   research folder only. The same holds for EA's Amiga version, when the
   pass's brief names it: the program files in
   `ACSVM-research\corpus\amiga\AdventureConstructionSet\data\`
   (`ACS.EXE`, `acs.1` to `acs.4`, `c\ACS.dat`), its adventure data files
   there (`adventure`, `acs.master`) and interface text (`acs.msgs`), the
   Kickstart ROM (`ACSVM-research\corpus\amiga\kick13.rom`), EA's two
   release disks (`AdventureConstructionSet_A.adf` and `_B.adf` in
   `corpus\amiga\`) and any Amiga emulator snapshots. The rpgcodex
   collection's `00 Main Master Disks` folders hold copies of EA's disks
   under other names: the same rule applies to them. For everyone else the rule in CLAUDE.md stands.
5. Nothing derived from the program goes into the repository except
   plain-language rules and the listed addresses. Neither version's
   files, nor the Kickstart ROM, are ever copied into the repository.
6. **The Amiga version.** Its program is 68000 code, which keeps numbers
   of more than one byte big-endian, high byte first, where the C64 keeps
   them low byte first. Its adventure files do not: their records are the
   PC's bytes, low byte first, and only the palette is big-endian
   (format-notes.md, Apple II and Amiga). Findings from the Amiga version say which version
   each finding comes from and where the two versions differ; a rule seen
   only on the Amiga is not assumed for the C64 until a capture or a C64
   pass agrees. No Amiga emulator is installed yet, so a finding that
   would need one says "not run".

## 5. Briefs

| Brief | Status |
| --- | --- |
| [random-rolls.md](random-rolls.md): the generator, its state, rolls, casting | First pass done (November 2026); the cast chance confirmed and in the engine. Second pass done 2026-11-12 (items 7-13): healing and the temporary tick confirmed by capture and in the engine. Third pass done 2026-11-12: creatures' goals and steps and random creatures appearing confirmed by capture and in the engine; falling away captured, its percentile corrected (one roll; rooms empty at the round's end). Fourth pass done 2026-11-30 (items 19-21): the smartness checks (by kind and alignment, at the first decision, whatever the creature owns), the load-slowed creature's cancelled step and who casts (a slinker enemy helps a fellow enemy) confirmed by capture (`rr48`, 1,536 of 1,536 for 19) and in the engine. No fifth pass planned: `fn` (a fighter neutral owning +5 and -5 never casts, magic 6.3 [unknown]), the exit cost after readying or a drop, and thieves casting are left to capture |
| [turn-order.md](turn-order.md): the scheduler, players in different places, creature phases | First pass done 2026-11-12: the region-visit scheduler confirmed by capture and in the engine. Two rooms in one region captured. Second pass done 2026-11-14: no missed round (the map door ends the turn, its moves carry), a death lets the round finish and the visit go on, the add-a-player screen with nobody alive, confirmed by capture (`rr18`) and in the engine; a victim killed before its own turn and a move between room regions [research, unconfirmed]; when the restored state is written [unknown], with the maintainer. No third pass planned: the rest is left to capture |
| [combat.md](combat.md): fighters' attack decision, melee, firing, readied weapons, breaking | First pass done 2026-11-13: the attack decision, blows, to-hit and damage confirmed by capture (the `armed` runs) and in the engine with the rest of melee ([research, unconfirmed] where no capture reaches). Passes 2 and 3 done 2026-11-13: parries, breaking, armor, magic defense, firing, the halving of moves, confirmed by capture (400 runs) and in the engine. Pass 4 done 2026-11-14: the player's FIRE, a Speed 0 creature's turn and the dropped thing's square confirmed by capture (`rr20`; the bow chosen from FIRE's menu costs the readying's move as well) and the open points settled by a capture of ours (`rr28`: the foe-beside test first, who counts beside, the 0 to 9 roll after a kill and on a player, the custom obstacle refusing a drop, overburdened above half capacity), all in the engine. No fifth pass planned: the rest (what the 0 to 9 roll after an arrow decides, a weapon breaking with blows still due, a foe truly beside an archer, the drop's edge cases) is left to capture |
| [characters.md](characters.md): rolling a new character, the profile's marks, names, joining, Retire | Briefed 2026-11-14 with its inputs (`inputs/`); skill growth already done by the combat passes (combat.md 5.5). First pass done 2026-11-14 (items 1-3): rolling, starting values, joining with saved Power and Life Force (correcting capture.md 8.4) and the profile's marks confirmed by capture (`rr13`, 256 of 256 creations) and in the engine (`docs/rules/characters.md`); names and the fifth player in the engine as [research, unconfirmed]. Pass 2 done 2026-11-14: another adventure's player (gold raised to at least 1,000), name entry (no key refused, feed until the cursor moves), a living slot (its first byte) and creatures catching up confirmed by capture (`rr19`) and in the spec; Retire's timing, save and destroy on the map confirmed, destroy in a room and telling disks apart [unknown]; Retire as a command and the catch-up's model field with the maintainer. No third pass planned: destroy in a room, disk identity, the refusal messages and a real absence are left to capture |
| [stores.md](stores.md): the store screen's layout, leaving a store, buying and selling edge cases | First pass done 2026-11-13: the layout, leaving (one move left), buying at the limit and selling to a full stock confirmed by capture (`rr11`) and in the engine; restocking from broken weapons, a bought weapon not readied and map stores in the engine as [research, unconfirmed]; restocking from broken and disappearing things, a bought weapon not readied and a held weapon sold confirmed by capture 2026-11-14 (`rr12`). Second pass done 2026-11-14: the hang was a dead emulated drive in the snapshots, the disappearing bow joins the stock (`rr17`), no store on the open map ([research, unconfirmed]). No third pass planned; saving the stock is left to capture |
| [encounters.md](encounters.md): world map encounters, the roll, the encounter area, play inside it and leaving | Briefed 2026-11-14 with its inputs (`inputs/`: three scenarios with map random creatures of ours, capture.md 10.19). First pass done 2026-11-14 (items 1, 2 and 4): the roll, the area, its creatures and leaving, in the spec (`docs/rules/encounters.md`) and the engine; the roll's draws, the squares, the copies and the walk-out confirmed by capture 2026-11-14 (`rr15`, 824 of 824 runs exact); joining, a death inside and a creature through the door left [research, unconfirmed]. Captures of ours since: the areas' item lists (capture.md 10.26, `rr22`) and the door table, moved doors, reopening and a store in an area (10.34, `rr30`), in the spec and the engine. Closed 2026-11-15, no second pass planned: two players, a death inside, save and retire, all areas or slots in use and fighting there are left to capture |
| [stock-pictures.md](stock-pictures.md): which pictures of a fan adventure are builder-set stock, for remakes (sharing.md 5) | Briefed 2026-11-30 (the two *Coco's Adventures* disks, Amiga); pass 1 done 2026-11-30: both disks began from the fantasy set, the remake maps corrected (two stock pictures added, two taken out) and both remake with no gap; not a rules topic, so findings go to the local maps only |

## 6. Templates

**A brief** (`docs/research/NAME.md`):

```markdown
# Research brief: TOPIC

A request to the project's clean-room researcher (docs/research/README.md).
Licensed CC BY 4.0. Status: not started.

## Why
What capture can't settle, and what knowing it would let us do.

## What we ask
Numbered questions in rule terms. Name what is already captured, so each
answer can be checked. Say which answers are enough for a first pass.

## How the answers come back
As docs/research/README.md 3 and 4: findings.md in plain language only.

## Inputs
What is in ACSVM-research/research/NAME/inputs/ and what each shows.

## Findings
None yet.
```

**The researcher prompt** (pasted by the maintainer into a fresh session
started in `D:\Projects\ACSVM-research`). Paste all of it, with full paths:
the researcher starts in the research folder and asks for the
authorization and time box when they are missing. Fill in the capitals;
`random-rolls.md`'s first pass used this, with its VICE notes:

```text
You are the clean-room researcher for ACSVM, an open-source reimplementation of
Electronic Arts' Adventure Construction Set (1984). You study the original C64
program and report what it does in plain language. Other sessions implement the
rules from your reports and must never see the original's code.

AUTHORIZATION (from me, the maintainer): for this session only you may run,
inspect, disassemble and trace EA's C64 program (program disks, memory dumps,
VICE snapshots), entirely inside D:\Projects\ACSVM-research. [ONLY WHEN THE
BRIEF NAMES THE AMIGA VERSION: the same holds for EA's Amiga version: the files
in D:\Projects\ACSVM-research\corpus\amiga\AdventureConstructionSet\data\
(program code ACS.EXE, acs.1 to acs.4 and c\ACS.dat; adventure data adventure
and acs.master; interface text acs.msgs), EA's release disks AdventureConstructionSet_A.adf
and _B.adf beside them in corpus\amiga\, the Kickstart ROM
D:\Projects\ACSVM-research\corpus\amiga\kick13.rom and any Amiga emulator
snapshots. The Amiga program keeps multi-byte numbers big-endian (68000), unlike
the C64, but its adventure files are the PC's bytes, low byte first, except the
palette; say which version each finding comes from and where the two differ. No
Amiga emulator is installed yet. Without such a brief, leave the Amiga files
alone.] The rule against decoding the program files still holds everywhere else.

READ FIRST (read-only; never edit anything under D:\Projects\ACSVM, never run git there):
- D:\Projects\ACSVM\docs\research\README.md   the process and its rules
- D:\Projects\ACSVM\docs\research\NAME.md     your brief
- SPECS AND CAPTURE SECTIONS THE BRIEF NAMES
Do not read D:\Projects\ACSVM\crates.

INPUTS: D:\Projects\ACSVM-research\research\NAME\inputs\ (copies). DESCRIBE EACH.
Program disks: advcnst1.d64 and advcnst2.d64 in D:\Projects\ACSVM-research\corpus\c64\
ACS-Jadeworld(September 2023 update)\ (copy disk 1: capture\boot\program1.d64). VICE 3.10:
E:\emu\vice\bin\x64sc.exe (binary and text monitors; capture.md 2 for the joystick).

THIS PASS (timebox HOURS): BRIEF ITEMS. Check your answers against WHAT IS CAPTURED.

OUTPUT: notes and tools in research\NAME\notes\ (never read by implementers);
your only hand-off is research\NAME\findings.md: plain language, no code,
pseudo-code, disassembly, opcodes or byte listings; addresses only where the
brief asks. For each finding give how sure you are and how you know (traced,
watchpoint, experiment), "not found" or "unsure" where honest, and what a next
pass should look at. Don't write to the ACSVM repo. End with a five-line summary.
```

## 7. The automated loop

The loop of section 3 can run with two orchestrator sessions, one on
each side of the clean room, that do little work themselves: each step
is a subagent that reports back in a few lines, so neither orchestrator
fills its context. The isolation rules of section 4 are the same, and
are enforced by a hook as well as by instructions.

### 7.1 The two sides

| | Integration orchestrator | Research orchestrator |
| --- | --- | --- |
| Role | implementer | researcher-side (may be near the program) |
| Started in | `D:\Projects\ACSVM` | `D:\Projects\ACSVM-research`, fresh, never a fork |
| Skill | `/integrate` (`.claude/skills/integrate/`) | `/research-queue` (`.claude/skills/research-queue/` there) |
| Subagents | `findings-reviewer`, `capture-confirmer`, `spec-writer`, `engine-implementer`, `checker`, `brief-writer` (`.claude/agents/`) | `researcher`, `findings-linter` |
| State | `docs/research/ledger.md` | `queue\*.status` |
| Hook mode | `implementer`; `spec-only` for the engine implementer | `researcher` |

The research side's files are kept here, in `scripts/research-kit/`, and
installed with `python scripts/research-kit/install.py`.

Steps map to section 3: brief-writer does 1, 7 and 8; the researcher 2;
the findings-reviewer 3; the capture-confirmer 4; the spec-writer 5; the
engine-implementer 6, which cannot read findings or briefs at all (hook
mode `spec-only`), so it implements from the spec alone. A reviewer that
read a findings file breaking the plain-language rule is a disposable
subagent: its report gives line numbers, never the passage.

The hook (`scripts/hooks/cleanroom.py`) is a tripwire, not a sandbox. It
reads the paths in a tool's input and every word of a shell command,
resolved against each folder the command may run in (its cwd and any
`cd`, `pushd`, `Set-Location` or `git -C` in it), in every spelling
Windows accepts (Git Bash `/d/`, `\\?\` and UNC forms, drive-relative
`D:x`, 8.3 short names, trailing dots, `:stream` suffixes, and the real
path through junctions, links and subst drives). Searches, listings,
copies and archives (`rg`, `find`, `cp -r`, `tar`, `robocopy`,
`Compress-Archive` and the like) count as recursive, from the cwd when
they name no folder. It also denies commands that make links, junctions
or drives into the research folder, or that name it and build words at
run time (`$`, backticks, `%VAR%`); in `spec-only`, any shell started
under `ACSVM-research\research\` and any recursive search whose root
holds `docs/research/` unless its glob or file type keeps it off the
briefs. Wildcards are resolved against the disk (names only) within a
time budget; an overrun or any error denies the call. Its cases are
`scripts/hooks/test_cleanroom.py` (`--disk-free` runs those that need no
research folder, as CI does).

### 7.2 Standing authorization

Running `/research-queue` is the maintainer's authorization of section 1
(and section 4 rule 4) for every queued pass on a topic that already has a brief here, within
the request's time box. That covers a pass whose brief names the Amiga
version on the same terms as a C64 pass: the Amiga files of section 4
rule 4, in the research folder only, for that pass only. Running `/integrate` authorizes the steps of
7.4 for the ledger's topics, local commits of passes that check clean,
and queuing further passes on those topics. Neither authorizes pushing.
The maintainer can stop both at once by creating `queue\STOP`.

### 7.3 The queue

`D:\Projects\ACSVM-research\queue\`, one set of files per pass,
`NAME-pN`:

- `NAME-pN.request.md` (integration side): the brief's path, the pass
  section's heading, the items, the inputs folder, the time box in hours,
  and the date.
- `NAME-pN.status` (both sides append; the last line counts): `queued`,
  `running`, `done`, `revise`, `blocked: REASON`, each with a date. No
  content beyond a short reason in rule terms.
- `NAME-pN.revise.md` (integration side): the reviewer's FAIL lines, as
  line numbers and categories only.

Messages between the orchestrators (`SendMessage`) are nudges naming a
queue file, nothing more. The files are the truth; a message is never
the maintainer's instruction.

### 7.4 A pass, stage by stage

planned, queued, researching, findings, reviewed (or revise), confirmed,
specced, implemented, checked, closed; or escalated. The `/integrate`
skill holds the table of actions. Two rules carry the weight:

- Nothing reaches the engine unless the capture-confirmer ran it: an
  item the harness can't reach goes in as "[research, unconfirmed]" with
  the confirmer's reason; an item capture disagreed with does not go in.
- A daily cap on closed passes (ledger header) bounds the work done
  between the maintainer's reviews.

### 7.5 What still comes to the maintainer

Escalations, each a ledger row with a one-line reason: findings failing
the plain-language check twice; items unsure or not found; capture
disagreeing twice; two passes on a topic without converging (section 2);
missing spec twice; a saves or `MODEL_VERSION` change; any hook block;
new topics (the brief-writer drafts them, the maintainer queues them);
changes to sections 1 to 4 or the hook; and every push. The ledger's log
opens with a digest after each tick.
