#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks the combat rules (docs/rules/combat.md, from the clean-room
researcher's three combat passes) against `acs-capture run mem --draws`
runs, roll by roll.

Cases (capture.md 10.14.7, 10.15 and 10.16): `armed` (rr6), the second
pass's `parry`, `break`, `once`, `mail`, `mail-magic`, `md1`, `md2`,
`md3-magic`, `bow` and `bow-line` (rr8), and the third pass's
`mail-parry`, `mail-skill`, `mail-heavy`, `mail-once`, `break-many`,
`md3-plain`, `mail-md1`, `bow-diag`, `bow-wall`, `bow-beside`, `bow-break`,
`bow-ready` and `bow-once` (rr9). The room: T (player, Speed 6,
Constitution and Life Force 40, the move-basic player's stats) on 4,4 (4,5
in `bow-beside`); EE (slot 0: an aggressive, brave enemy, Speed 3,
Constitution and Life Force 20) on 6,4 holding our blade, or holding (or
owning) our bow on 9,4, 9,7 or 5,4; FF (bow-line, slot 1: a friend of
Speed 0) on 6,4; an obstacle on 5,4 in `bow-wall`.

From the turn-end snapshot: T's last idle move, then rounds of EE's turn
(Power drift, the top-of-turn die, the two smartness checks of 0..9, its
moves halved rounding up with T beside it, readying, then before each step
the firing check (combat 8.1: a held bow, T in range, T not beside, the
line of fire clear) and otherwise a step by creaturecheck.py's rule with
T's square open at cost 1 while EE owns a melee weapon, closed otherwise,
until the chosen square is T's: the attack), the round's end (the slot
roll, then the room's random-creature percentile; no random creature here)
and T's turn (drift, the die, then its bar waited out: 6 moves, 3 with EE
beside it), until the draws run out.

    python scripts/combatcheck.py RUNS.jsonl [--case NAME] [--reach trunc] [-v]

The player's attack (capture.md 10.14.10, rr8): `player-friend` and
`player-neutral-set`, T pushing into slot 0 on 5,4. A Speed 0 creature
(capture.md 10.24, rr16 and rr20): `still-hurt`, `still-whole`,
`still-enemy` and `still-bow`, slot 0 on 9,4.

The player's FIRE (capture.md 10.24, 10.32): `fire-e5`, `fire-e3`,
`fire-e0`, `ready-e5` (rr20), `kill-e5` (`--kill-roll`) and `fire-u`, the
target another player (`--player-roll`) (rr28). rr31 (capture.md 10.35):
`still-melee`, `sm-d8`, `sm-d16`, `sm-d24` (a Speed 0 fighter beside T,
`--still-first`), `bow-adj`, `ready-melee`, `brk-parry`, `mb-mail`,
`mb-mmail`; `--build-round` (combat 4.1.2); the FIRE cases' `--cls`,
`--wis`, `--arrow-rule` and `--arrow-roll` (EE's class byte after each
damaging arrow).

Compares the predicted values of every watched byte (T's Life Force, Power,
Parry, Armor skill, weapon and armor; EE's Life Force, Power, weapon and
square) with the run's, glitch reads dropped and nothing after a death (the
game resets the records). `--reach trunc` halves the arrow's path toward
the shooter instead of rounding down, to show the runs tell them apart.
"""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from creaturecheck import Draws, dist  # noqa: E402

INSIDE = (1, 13, 1, 8)
T_START = (4, 4)
BLADE, BOW, MAIL = 59, 41, 40
SAMPLE = 20000  # instructions between watch reads
# The Life Force the damage share is taken from (combat 4.2): "life" as it
# stands, or "con" capped at the Constitution (blowcheck.py --share, 10.39).
SHARE = "life"
BUILD_ROUND = {"trunc": True}  # combat 4.1.2: Build x P / 30 toward 0, not down


def clamp(v):
    return max(14, min(90, v))


def half(v):
    return v >> 1  # rounds down, negative numbers too


class Out(Exception):
    pass


def blade(**kw):
    w = {"thing": BLADE, "power": 10, "adj": 0, "brk": 0, "magic": False, "once": False}
    w.update(kw)
    return w


MAILS = {
    "mail": {"thing": MAIL, "power": 2, "adj": -30, "brk": 15, "magic": False, "once": False},
    "mail-magic": {"thing": MAIL, "power": 2, "adj": -30, "brk": 0, "magic": True, "once": False},
    "mail-nb": {"thing": MAIL, "power": 2, "adj": -30, "brk": 0, "magic": False, "once": False},
    "mail-heavy": {"thing": MAIL, "power": 12, "adj": -30, "brk": 15, "magic": False, "once": False},
    "mail-once": {"thing": MAIL, "power": 2, "adj": -30, "brk": 0, "magic": False, "once": True},
    "mail-magic15": {"thing": MAIL, "power": 2, "adj": -30, "brk": 15, "magic": True, "once": False},
}


def bow(**kw):
    w = {"thing": BOW, "power": 10, "adj": 0, "brk": 0, "magic": False, "once": False, "range": 7}
    w.update(kw)
    return w


def case(t_weapon=None, t_armor=None, md=0, ee_weapon=None, ee_at=(6, 4), ff=False, **kw):
    # `still`: slot 0 has Speed 0 and takes this many smartness checks
    # (combat.md pass 4 item 2); `gaps`: check that T's idle moves are the
    # draws that come after a pause (its bar draining), and only they.
    c = {"tw": t_weapon, "ta": t_armor, "md": md, "ew": ee_weapon, "eat": ee_at, "ff": ff,
         "t_at": T_START, "t_last": 6, "armor_skill": 0, "ee_dex": 13, "ee_owns": None, "obstacles": set(),
         "still": None, "ee_con": 20, "gaps": False, "t_idles": None}
    c.update(kw)
    return c


# Pass 2 (capture.md 10.15, rr8) and pass 3 (10.16, rr9).
CASES = {
    "armed": case(None, None, 0, blade()),
    "parry": case(blade(), None, 0, blade()),
    "break": case(blade(brk=15), None, 0, blade(brk=15)),
    "once": case(None, None, 0, blade(once=True)),
    "mail": case(None, MAILS["mail"], 0, blade()),
    "mail-magic": case(None, MAILS["mail-magic"], 0, blade()),
    "md1": case(None, None, 1, blade()),
    "md2": case(None, None, 2, blade()),
    "md3-magic": case(None, None, 3, blade(magic=True)),
    "bow": case(None, None, 0, bow(), (9, 4)),
    "bow-line": case(None, None, 0, bow(), (9, 4), True, gaps=True),
    "mail-parry": case(blade(), MAILS["mail"], 0, blade()),
    "mail-skill": case(blade(), MAILS["mail-nb"], 0, blade(), armor_skill=20),
    "mail-heavy": case(None, MAILS["mail-heavy"], 0, blade()),
    "mail-once": case(None, MAILS["mail-once"], 0, blade()),
    "break-many": case(blade(brk=15), None, 0, blade(brk=15), ee_dex=31),
    "md3-plain": case(None, None, 3, blade()),
    "mail-md1": case(None, MAILS["mail-nb"], 1, blade()),
    "bow-diag": case(None, None, 0, bow(), (9, 7)),
    "bow-wall": case(None, None, 0, bow(), (9, 4), obstacles={(5, 4)}),
    # T on 4,5 with 1 of 3 moves left (the researcher's pass 3 P3.5).
    "bow-beside": case(None, None, 0, bow(), (5, 4), t_at=(4, 5), t_last=3),
    "bow-break": case(None, None, 0, bow(brk=15), (9, 4)),
    "bow-ready": case(None, None, 0, None, (9, 4), ee_owns=bow()),
    "bow-once": case(None, None, 0, bow(once=True), (9, 4)),
    # Pass 4 (capture.md 10.24, rr16 and rr20): slot 0 of Speed 0 on 9,4.
    # FF a peaceful friend (one smartness check), NN an aggressive brave
    # enemy with no weapon (two), EE as in `bow` (two).
    "still-hurt": case(ee_at=(9, 4), still=1, ee_con=40, gaps=True),
    "still-whole": case(ee_at=(9, 4), still=1, ee_con=40, gaps=True),
    "still-enemy": case(ee_at=(9, 4), still=2, ee_con=40, gaps=True),
    "still-bow": case(None, None, 0, bow(), (9, 4), still=2, gaps=True),
    # capture.md 10.32 and 10.35 (rr28, rr31): EE of Speed 0 holding the
    # blade on 5,4, T beside it on 4,4 holding nothing, from T's first room
    # turn with 2 of 6 moves left (rr28's enter2.txt); EE's Dexterity 13
    # (rr28 `still-melee`), 8, 16 or 24 (rr31 `sm-d8` ..).
    "still-melee": case(None, None, 0, blade(), (5, 4), still=2, t_idles=[6, 6]),
    "sm-d8": case(None, None, 0, blade(), (5, 4), still=2, t_idles=[6, 6], ee_dex=8),
    "sm-d16": case(None, None, 0, blade(), (5, 4), still=2, t_idles=[6, 6], ee_dex=16),
    "sm-d24": case(None, None, 0, blade(), (5, 4), still=2, t_idles=[6, 6], ee_dex=24),
    # rr31 (10.35): EE of Speed 3 holding the bow on 5,4, T truly beside it
    # on 4,4 (bow-beside had T diagonal), from T's first room turn as above.
    "bow-adj": case(None, None, 0, bow(), (5, 4), t_idles=[6, 6]),
    # rr31: break-many with T's Parry 127 (a parry chance of 90), so EE's
    # blade (break chance 15) breaks often with blows still due.
    "brk-parry": case(blade(brk=15), None, 0, blade(brk=15), ee_dex=31),
    # rr31: EE's blade magic against T's plain or magic mail (break chance 15).
    "mb-mail": case(None, MAILS["mail"], 0, blade(magic=True)),
    "mb-mmail": case(None, MAILS["mail-magic15"], 0, blade(magic=True)),
    # rr31: EE of Speed 3 owning the blade, not holding it, on 5,4 beside T
    # (combat 6.2: it readies the blade, one move, before its first step).
    "ready-melee": case(None, None, 0, None, (5, 4), ee_owns=blade(), t_idles=[6, 6]),
}


def inside(sq):
    return INSIDE[0] <= sq[0] <= INSIDE[1] and INSIDE[2] <= sq[1] <= INSIDE[3]


def beside(a, b):
    return dist(a, b) == 1


def tdiv(a, b):
    """Division dropping the fraction (toward 0)."""
    q = abs(a) // abs(b)
    return q if (a >= 0) == (b > 0) else -q


def line_clear(src, dst, obstacles):
    """Combat 8.1: 19 points, j/20 of the way between the squares' middles,
    in twentieths of a square; none on a wall or obstacle square."""
    for j in range(1, 20):
        sq = ((20 * src[0] + 10 + j * (dst[0] - src[0])) // 20, (20 * src[1] + 10 + j * (dst[1] - src[1])) // 20)
        if not inside(sq) or sq in obstacles:
            return False
    return True


def arrow(src, dst, dev, side, rng, obstacles, mid="floor"):
    """Combat 8.5: the squares the arrow reaches, in order, and whether a
    wall or obstacle stopped it. Sixteenths of a square throughout."""
    d = -dev if side == 1 else dev
    ax, ay = 16 * (dst[0] - src[0]), 16 * (dst[1] - src[1])
    nx, ny = ax + tdiv(ay * d, 100), ay - tdiv(ax * d, 100)
    m = max(abs(nx), abs(ny))
    ex, ey = tdiv(nx * rng * 16, m), tdiv(ny * rng * 16, m)
    p = {0: (16 * src[0] + 8, 16 * src[1] + 8)}
    p[64] = (p[0][0] + ex, p[0][1] + ey)

    def fill(i, j):
        if j - i < 2:
            return
        k = (i + j) // 2
        if mid == "floor":
            p[k] = ((p[i][0] + p[j][0]) // 2, (p[i][1] + p[j][1]) // 2)
        else:
            o = p[0]
            p[k] = tuple(o[n] + tdiv(p[i][n] + p[j][n] - 2 * o[n], 2) for n in (0, 1))
        fill(i, k)
        fill(k, j)

    fill(0, 64)
    out, seen = [], {tuple(src)}
    for k in range(1, 65):
        x, y = p[k]
        sq = (x // 16, y // 16)
        if not (0 <= sq[0] <= INSIDE[1] + 1 and 0 <= sq[1] <= INSIDE[3] + 1):
            return out, False
        ex_, ey_ = x % 16 in (0, 15), y % 16 in (0, 15)
        if not inside(sq) or sq in obstacles:
            if not (ex_ and ey_):
                return out, True
            continue
        if not ex_ and not ey_ and sq not in seen:
            seen.add(sq)
            out.append(sq)
    return out, False


def fighter(name, at, weapon, armor, md, life, con):
    # The move-basic player's stats, which our creatures share.
    return {
        "name": name, "at": at, "life": life, "con": con, "power": 13, "wis": 13, "dex": 13,
        "size": 9, "dodge": 30, "parry": 26, "armor_skill": 0, "melee": 31, "missile": 22,
        "weapon": dict(weapon) if weapon else None, "armor": dict(armor) if armor else None, "md": md,
    }


def wound(f):
    return 30 * (f["con"] - f["life"]) // f["con"] if f["life"] < f["con"] else 0


def term(f):
    a = f["armor"]
    if not a:
        return 0
    return min(a["adj"] + f["armor_skill"], max(a["adj"], 0))


def melee_weapon(f):
    w = f["weapon"]
    return w if w and "range" not in w else None


class Sim:
    def __init__(self, d, case, start, watch, reach, still_rule="pass4", still_first=1):
        self.still_rule = still_rule
        # Combat 3.1: the blows' first term when the full moves are 0.
        self.still_first = still_first
        self.attack_blows = []  # each attack's blows, as counted
        c = CASES[case]
        self.c = c
        self.d = d
        self.reach = reach
        self.obstacles = c["obstacles"]
        sv = dict(zip(watch, start))
        self.t = fighter("T", c["t_at"], c["tw"], c["ta"], c["md"], sv.get("F5A2", 40), 40)
        self.t["power"] = sv.get("F5A4", 13)
        self.t["parry"] = sv.get("F5A6", 26)
        self.t["armor_skill"] = sv.get("F5A7", c["armor_skill"])
        self.ee = fighter("EE", c["eat"], c["ew"], None, 0, sv.get("E1A6", 20), c["ee_con"])
        self.ee["power"] = sv.get("E1A8", 13)
        self.ee["missile"] = sv.get("E1AD", 22)
        self.t["dodge"] = sv.get("F5A5", 30)
        self.ee["dex"] = c["ee_dex"]
        # What EE owns: the weapon it holds, or one it owns but doesn't hold.
        self.ee["owns"] = [w for w in (self.ee["weapon"], c["ee_owns"] and dict(c["ee_owns"])) if w]
        self.ff = fighter("FF", (6, 4), None, None, 0, 40, 40) if c["ff"] else None
        self.shot_starts = []  # the draw index at which each shot begins
        self.idle_draws = []  # the draw index of each of T's idle moves
        self.after_shots = set()  # the draw index after each shot's flight
        self.vals = {}  # address -> predicted values in order
        self.notes = []
        self.dead = False
        self.counts = {"to-hit": 0, "counter to-hit": 0, "parry roll": 0, "parries": 0, "damaging": 0,
                       "melee checks": 0, "armor breaks": 0, "weapon breaks": 0, "gone": 0, "stopped": 0,
                       "shots": 0, "dodge rolls": 0, "dodges": 0, "arrow hits": 0,
                       "armor checks": 0, "readied": 0, "steps": 0, "halved turns": 0, "stopped arrows": 0,
                       "still turns": 0, "idle heals": 0}
        self.record()

    def take(self, n):
        try:
            return self.d.take(n)
        except IndexError:
            raise Out

    def record(self):
        t, ee = self.t, self.ee
        now = {
            "F5A2": t["life"], "F5A4": t["power"], "F5A6": t["parry"], "F5A7": t["armor_skill"],
            "F5B3": t["weapon"]["thing"] if t["weapon"] else 0,
            "F5B4": t["armor"]["thing"] if t["armor"] else 0,
            "E1A6": ee["life"], "E1A8": ee["power"],
            "E1B7": ee["weapon"]["thing"] if ee["weapon"] else 0,
            "E1B0": ee["at"][0], "E1B1": ee["at"][1],
            "F5A5": t["dodge"], "E1AD": ee["missile"],
        }
        if self.ff:
            now["E1CB"] = self.ff["life"]
        for k, v in now.items():
            s = self.vals.setdefault(k, [])
            if not s or s[-1] != v:
                s.append(v)

    def note(self, s):
        self.notes.append(s)

    # Section 4 and 4.2.
    def damage(self, a, w, d, heavy_roll=True):
        heavy = self.take(100) < a["dex"]
        p = w["power"]
        build = max(0, min(30, a["dex"] + a["size"] - 6)) - 15
        # Combat 4.1.2: how a negative Build rounds (`--build-round`).
        dmg = (tdiv(build * p, 30) if BUILD_ROUND["trunc"] else build * p // 30) + p
        if heavy:
            dmg += half(p)
        dmg = min(dmg, 3 * p // 2)
        lost_armor = None
        ar = d["armor"]
        if ar and dmg > 0 and not (w["magic"] and not ar["magic"]):
            if not w["magic"] and ar["magic"]:
                dmg = half(dmg + 1)
            dmg -= ar["power"]
            reached = dmg >= 0
            dmg = max(0, dmg)
            if reached and self.take(100) < ar["brk"]:
                lost_armor = True
            if ar["once"]:
                lost_armor = True
        if lost_armor:
            d["armor"] = None
            self.counts["armor breaks"] += 1
            self.note(f"{d['name']}'s armor goes")
        stopped = False
        if dmg > 0:
            md = d["md"]
            if md == 1 and not w["magic"]:
                dmg = half(dmg + 1)
            elif md in (2, 3) and not w["magic"]:
                stopped = True
            elif md == 3 and w["magic"]:
                dmg = half(dmg + 1)
        if stopped:
            self.counts["stopped"] += 1
            self.record()
            return "stopped", 0
        if dmg > 0:
            life = min(d["life"], d["con"]) if SHARE == "con" else d["life"]
            share = min(dmg * d["power"] // (d["power"] + life), (d["power"] + 1) // 2)
            d["power"] = max(0, d["power"] - 2 * share)
            d["life"] = max(0, d["life"] - (dmg - share))
            self.counts["damaging"] += 1
        self.record()
        return "hit", dmg

    def learn(self, f, skill):
        if self.take(100) > f[skill] and f[skill] < 127:
            f[skill] += 1
            self.record()

    def learn_armor(self, f):
        self.counts["armor checks"] += 1
        if self.take(100) < clamp(65 - f["armor_skill"]):
            f["armor_skill"] += 1
            self.record()

    def lose(self, f):
        w = f["weapon"]
        f["weapon"] = None
        if "owns" in f:
            f["owns"] = [o for o in f["owns"] if o is not w]

    # 3.3: one blow with `n` blows left; returns (outcome, damage, stop).
    def blow(self, a, d, n, counter):
        w = a["weapon"]
        chance = clamp(w["adj"] + term(a) + a["melee"] + 5 * n - 20 + a["power"] // 4 - wound(a))
        self.counts["counter to-hit" if counter else "to-hit"] += 1
        if self.take(100) >= chance:
            return "miss", 0, False
        self.counts["melee checks"] += 1
        self.learn(a, "melee")
        if term(a) < 0:
            self.learn_armor(a)
        dw = melee_weapon(d)
        pc = 0
        if dw:
            pc = clamp(d["parry"] + half(dw["adj"]) + half(-wound(d)) + term(d) + half(d["power"]) + 15 - d["size"])
        self.counts["parry roll"] += 1
        if self.take(100) < pc:
            self.counts["parries"] += 1
            self.learn(d, "parry")
            if self.take(100) < 30 and term(d) < 0:
                self.learn_armor(d)
            if self.take(100) < w["brk"]:
                self.lose(a)
                self.counts["weapon breaks"] += 1
                self.note(f"{a['name']}'s weapon breaks")
                self.record()
                return "parried", 0, not counter
            return "parried", 0, False
        out, dmg = self.damage(a, w, d)
        if out == "stopped":
            return "stopped", 0, True
        if dmg > 0 and w["once"]:
            self.lose(a)
            self.counts["gone"] += 1
            self.note(f"{a['name']}'s weapon goes")
            self.record()
            return "hit", dmg, not counter
        return "hit", dmg, False

    def attack(self, a, d, left, full):
        dex_term = a["dex"] // 8
        blows = max(1, (4 * left // full if full else getattr(self, "still_first", 1)) + dex_term - 1)
        trace = [blows]
        if hasattr(self, "attack_blows"):
            self.attack_blows.append(blows)
            self.counts[f"attacks of {blows}"] = self.counts.get(f"attacks of {blows}", 0) + 1
        while blows > 0 and a["life"] > 0 and d["life"] > 0:
            out, dmg, stop = self.blow(a, d, blows, False)
            if out == "hit" and dmg > 0:
                blows -= 2
            elif out == "miss" and melee_weapon(d) and d["life"] > 0:
                cout, cdmg, stop2 = self.blow(d, a, blows, True)
                blows -= 1
                if cout == "hit" and cdmg > 0:
                    blows -= 1
                trace.append(f"m/c{cout[0]}{cdmg or ''}")
                if stop2:
                    break
                continue
            else:
                blows -= 1
            trace.append(f"{out[0]}{dmg or ''}")
            if stop or not melee_weapon(a):
                break
        self.note(f"{a['name']} attacks: {trace}")
        self.check_dead()

    def after_hit(self, f):
        """A damaging arrow's aftermath; the player's shots take combat 7's
        class change here (fire_check)."""

    def check_dead(self):
        if self.t["life"] <= 0 or self.ee["life"] <= 0:
            self.note("death")
            self.dead = True
            raise Out

    def heal(self, f):
        if f["life"] < f["con"]:
            f["life"] += 1
            self.record()

    def drift(self, f):
        if f["power"] < f["wis"]:
            f["power"] += 1
        elif f["power"] > f["wis"]:
            f["power"] -= 1
        self.record()

    # P2.5: EE's shots at T.
    def fire(self, a, left, aim=None):
        """`aim`: the square fired at (the player's cursor); a creature fires
        at T. Either way it sets only the arrow's direction."""
        w = a["weapon"]
        shots = max(1, a["dex"] // 8) + left // 2
        for i in range(shots):
            after = shots - 1 - i
            acc = a["missile"] + w["adj"] + term(a) + half(half(a["power"]) - wound(a)) - (5 * after - 20)
            spread = clamp(100 - acc)
            self.counts["shots"] += 1
            self.shot_starts.append(self.d.i)
            if self.take(100) < w["brk"]:
                self.lose(a)
                self.counts["weapon breaks"] += 1
                self.note("the bow breaks")
                self.record()
                return
            dev = self.take(spread)
            side = self.take(2)
            self.after_shots.add(self.d.i)  # the arrow's flight
            squares, stopped = self.reach(a["at"], aim or self.t["at"], dev, side, w["range"], self.obstacles)
            by_sq = {}
            for f in (self.t, self.ff):
                if f:
                    by_sq.setdefault(f["at"], []).append(f)
            hit_any = None
            for f in [f for sq in squares for f in by_sq.get(sq, [])]:
                self.learn(a, "missile")
                dc = clamp(f["dodge"] + 2 * term(f) + half(f["power"]) - wound(f) + 3 * (10 - f["size"]))
                self.counts["dodge rolls"] += 1
                if self.take(100) < dc:
                    self.counts["dodges"] += 1
                    self.learn(f, "dodge")
                    if self.take(100) < 30 and term(f) < 0:
                        self.learn_armor(f)
                    continue
                self.counts["arrow hits"] += 1
                if self.damage(a, w, f)[1] > 0:
                    self.after_hit(f)
                hit_any = f["name"]
                break
            if stopped and not hit_any:
                self.counts["stopped arrows"] += 1
            sign = "-" if side else "+"
            self.note(f"shot from {a['at']} dev {sign}{dev} of {spread}: {hit_any or ('stopped' if stopped else '-')}")
            self.check_dead()
            if w["once"]:
                self.lose(a)
                self.counts["gone"] += 1
                self.note("the bow goes")
                self.record()
                return

    def run(self):
        t, ee = self.t, self.ee
        try:
            for n in self.c["t_idles"] or [self.c["t_last"]]:  # T's last idle moves
                if self.take(n) == 0:
                    self.heal(t)
            while True:
                self.ee_turn()
                if self.ff:
                    self.ff_turn()
                # The round's end: the slot roll, then one percentile
                # (creatures 2.4's when the slot is EE's, else the room's
                # random-creature roll).
                self.take(16)
                self.take(100)
                # T's turn.
                self.drift(t)
                if self.take(6) == 1:
                    self.heal(t)
                # Creatures 2.6: halved, rounding up, with a foe beside.
                full = 3 if beside(ee["at"], t["at"]) else 6
                for _ in range(full):
                    self.idle_draws.append(self.d.i)
                    if self.take(full) == 0:
                        self.heal(t)
        except Out:
            pass

    def ff_turn(self):
        self.still_turn(self.ff, 1, {self.ee["at"]})

    def still_turn(self, f, checks, others):
        """A Speed 0 creature's turn (the researcher's pass 4, P4.2): drift,
        the die, its smartness checks, then one action: firing if the rule
        holds (one shot), else a step roll of 0..2 for each open square
        beside it (south, north, east, west), the step onto an ordinary
        square cancelled, and the idle move, which heals 1 with no draw
        while below Constitution."""
        self.counts["still turns"] += 1
        self.drift(f)
        if self.take(6) == 1:
            self.heal(f)
        if self.still_rule == "fit":
            # capture.md 10.14.10's fit on bow-line: two rolls of 0..9, a
            # percentile, a roll of 0..2, then a roll of 0..0 that heals.
            for n in (10, 10, 100, 3):
                self.take(n)
            if self.take(1) == 0:
                self.heal(f)
            return
        for _ in range(checks):
            self.take(10)
        if f is self.ee and self.can_fire(f):
            self.fire(f, 0)
            return
        t = self.t
        best = None
        for dx, dy in [(0, 1), (0, -1), (1, 0), (-1, 0)]:
            sq = (f["at"][0] + dx, f["at"][1] + dy)
            if not inside(sq) or sq in others or sq in self.obstacles:
                continue
            if sq == t["at"] and not melee_weapon(f):
                continue
            r = self.take(3)
            cost = 1 if sq == t["at"] else 2
            score = 3 * dist(sq, t["at"]) + 5 * cost + 4 * r
            if best is None or score < best[0]:
                best = (score, sq)
        # The step onto T's square is the attack (capture.md 10.32); any
        # other is cancelled.
        if best and best[1] == t["at"]:
            self.attack(f, t, 0, 0)
            return
        if f["life"] < f["con"]:
            self.counts["idle heals"] += 1
        self.heal(f)

    def can_fire(self, ee):
        """Combat 8.1: holding a missile weapon, the goal in range, no foe
        beside, the line clear."""
        w, t = ee["weapon"], self.t
        if not (w and "range" in w):
            return False
        r = max(abs(t["at"][0] - ee["at"][0]), abs(t["at"][1] - ee["at"][1]))
        return r <= w["range"] and not beside(ee["at"], t["at"]) and line_clear(ee["at"], t["at"], self.obstacles)

    def ee_turn(self):
        ee, t = self.ee, self.t
        if self.c["still"]:
            self.still_turn(ee, self.c["still"], {self.ff["at"]} if self.ff else set())
            return
        self.drift(ee)
        if self.take(6) == 1:
            self.heal(ee)
        self.take(10)
        self.take(10)
        # Creatures 2.6: the turn's moves halved, rounding up, with a foe beside.
        full = 3
        if beside(ee["at"], t["at"]):
            full = (full + 1) // 2
            self.counts["halved turns"] += 1
        moves = full
        # Combat 6.2: readying, one move a change.
        kind_missile = not beside(ee["at"], t["at"])
        want = next((w for w in ee["owns"] if ("range" in w) == kind_missile), None)
        if want and ee["weapon"] is not want:
            ee["weapon"] = want
            moves -= 1
            self.counts["readied"] += 1
            self.record()
        me, stood = ee["at"], {ee["at"]}
        attack = False
        others = {self.ff["at"]} if self.ff else set()
        while moves > 0:
            if self.can_fire(ee):
                self.fire(ee, moves)
                return
            best = None
            for dx, dy in [(0, 1), (0, -1), (1, 0), (-1, 0)]:
                sq = (me[0] + dx, me[1] + dy)
                if not inside(sq) or sq in others or sq in self.obstacles:
                    continue
                if sq == t["at"] and not melee_weapon(ee):
                    continue  # closed (combat 2.3)
                r = self.take(3)
                cost = 1 if sq == t["at"] else (4 if sq in stood else 2)
                score = 3 * dist(sq, t["at"]) + 5 * cost + 4 * r
                if best is None or score < best[0]:
                    best = (score, sq)
            if best is None:
                break
            if best[1] == t["at"]:
                attack = True
                break
            me = best[1]
            stood.add(me)
            moves -= 1
            self.counts["steps"] += 1
            ee["at"] = me
            self.record()
        if attack:
            self.attack(ee, t, moves, full)
        else:
            for _ in range(moves):
                if self.take(full) == 0:
                    self.heal(ee)


def draw_times(stores):
    """The time of each draw, paired as creaturecheck.Draws pairs them."""
    out, i = [], 0
    while i + 1 < len(stores):
        a, b = stores[i]["raw"], stores[i + 1]["raw"]
        if (a * 69 + 131) & 0xFF == b:
            out.append(stores[i + 1]["t"])
            i += 2
        else:
            i += 1
    return out


def banked_times(v):
    con = dict(zip(v["watch"], v["start"])).get("E1A3")
    return {c["t"] for c in v["changes"] if c["addr"] == "E1A3" and c["to"] != con}


def observed(v):
    """Each watched byte's values in order, with the glitch reads dropped:
    the samples at which EE's Constitution byte (which never changes here)
    reads something else are memory banked in (capture.md 10.14.3). The
    sample that reads the room again holds the real values, which may have
    changed meanwhile."""
    start = dict(zip(v["watch"], v["start"]))
    banked = banked_times(v)
    seqs = {k: [val] for k, val in start.items()}
    for c in v["changes"]:
        if c["t"] in banked or c["addr"] == "E1A3":
            continue
        a = c["addr"]
        if seqs[a][-1] != c["to"]:
            seqs[a].append(c["to"])
    return seqs


REACH = {
    # Combat 8.5 (the researcher's pass 3): sixteenths, 64 halving points
    # rounded down. "trunc" rounds the halving toward the shooter instead,
    # to see whether the runs tell the two apart.
    "sixteenths": arrow,
    "trunc": lambda *a: arrow(*a, mid="trunc"),
}


# The player's attack (combat 2.7, 7; capture.md 10.14.10, rr8): T (holding the
# blade, 5 of 6 moves left) pushes east into slot 0 on 5,4, a creature of
# Constitution and Life Force 40 holding nothing, of this class (alignment
# 0 thief .. 3 friend, plus 4 if aggressive) and Wisdom.
PLAYER_CASES = {"player-friend": (3, 13), "player-neutral-set": (1 + 4, 10)}


def player_check(v, case):
    """T's blows from the first draw at the attack (the blows-left byte's
    first write); returns the predicted values of slot 0's Life Force,
    Power and class byte, and a note."""
    cls, wis = PLAYER_CASES[case]
    times = draw_times(v["draws"])
    banked = banked_times(v)
    start = dict(zip(v["watch"], v["start"]))
    first_write = next((c["t"] for c in v["changes"] if c["addr"] == "B799" and c["t"] not in banked), None)
    if first_write is None:
        return None, "no attack (the blows-left byte never written)", {}
    k = next((j for j, t in enumerate(times) if t >= first_write - SAMPLE), None)
    if k is None:
        return None, "no draw at or after the attack", {}
    d = Draws([x["raw"] for x in v["draws"]])
    d.i = k
    t = fighter("T", T_START, blade(), None, 0, 40, 40)
    ff = fighter("FF", (5, 4), None, None, 0, start["E1A6"], 40)
    ff["power"], ff["wis"] = start["E1A8"], wis
    byte = (start["E1A7"] & 0x8F) | (cls << 4)
    vals = {"E1A6": [ff["life"]], "E1A8": [ff["power"]], "E1A7": [byte]}
    sim = Sim.__new__(Sim)
    sim.d, sim.vals, sim.notes = d, {}, []
    sim.counts = {k_: 0 for k_ in ("to-hit", "counter to-hit", "parry roll", "parries", "damaging", "melee checks",
                                   "armor breaks", "weapon breaks", "gone", "stopped", "armor checks")}
    sim.t, sim.ee, sim.ff = t, ff, None
    sim.record = lambda: None

    def push():
        for a, val in (("E1A6", ff["life"]), ("E1A8", ff["power"]), ("E1A7", (byte & 0x8F) | (cls << 4))):
            if vals[a][-1] != val:
                vals[a].append(val)

    blows = max(1, 4 * 5 // 6 + t["dex"] // 8 - 1)
    trace = [blows]
    try:
        while blows > 0 and ff["life"] > 0:
            out, dmg, _ = sim.blow(t, ff, blows, False)
            if out == "hit" and dmg > 0:
                blows -= 2
                # Combat 7: one change a damaging blow.
                align, aggressive = cls & 3, cls & 4
                if align == 3:
                    cls = 1 | aggressive
                elif not aggressive and align in (0, 1, 2):
                    cls |= 4
                elif align == 1 and aggressive:
                    smart = wis > 14 or (6 <= wis <= 14 and d.take(10) < wis - 5)
                    if smart:
                        cls = 2 | 4
                push()
            else:
                blows -= 1
            trace.append(f"{out[0]}{dmg or ''}")
    except (IndexError, Out):
        # The run ended inside the attack: what was compared may pass, but
        # the attack was not seen through (incomplete, not right).
        return None, f"out of draws: T attacks: {trace}, class {cls}", sim.counts
    return vals, f"T attacks: {trace}, class {cls}", sim.counts


# The player firing (combat.md pass 4 item 1, capture.md 10.24): T (holding
# the bow, 5 of 6 moves left) on 4,4 has chosen FIRE and put the cursor
# on this square; the run presses the button. EE (the `armed` enemy,
# holding the blade, Constitution and Life Force 20) on 9,4.
# ready-e5: the bow chosen from the FIRE menu first (ready5/), cursor on EE.
# kill-e5 (rr28, capture.md 10.32): fire-e5 with EE at Life Force 1, so its
# first damaging arrow kills it. `--kill-roll` says whether the roll of
# 0..9 comes after that arrow; after the kill the firing ends, and the
# round's end follows (the slot roll of 0..15 and the room's percentile)
# before T's next turn's bar fills (`$719A` rising).
# fire-u (rr28): two players; T on 5,4 at its second room turn (12 moves),
# the cursor on U, the second player (record at $F5C4: Life Force +3,
# Power +5, Dodge +6), beside it on 4,4. `--player-roll` says whether the roll of 0..9 follows a
# damaging arrow on a player.
FIRE_CASES = {"fire-e5": (9, 4), "fire-e3": (7, 4), "fire-e0": (4, 4), "ready-e5": (9, 4), "kill-e5": (9, 4),
              "fire-u": (4, 4)}
# The target: name, square, its Life Force, Power and Dodge bytes, its
# Constitution, T's square, its weapon.
FIRE_TARGETS = {"EE": ("EE", (9, 4), ("E1A6", "E1A8", "E1A9"), 20, T_START, blade()),
                "fire-u": ("U", (4, 4), ("F5C7", "F5C9", "F5CA"), 40, (5, 4), None)}


def arrow_class(cls, wis, r):
    """Combat 7's change of class after a damaging blow (alignment 0 thief
    .. 3 friend, + 4 if aggressive), the aggressive neutral's smartness
    check taking the roll r of 0..9."""
    align, aggressive = cls & 3, cls & 4
    if align == 3:
        return 1 | aggressive
    if not aggressive:
        return cls | 4
    if align == 1 and (wis > 14 or (6 <= wis <= 14 and r < wis - 5)):
        return 2 | 4
    return cls


def fire_check(v, case, reach, kill_roll=True, player_roll=False, cls=None, wis=13, arrow_rule="sect7",
               arrow_roll="smart"):
    """T's shots from the run's first draw; returns the predicted values of
    the target's Life Force and Power, its Dodge skill, T's Missile skill
    and the moves left, the draw index each shot starts at, and a note.
    The target is EE, or in `fire-u` the second player U (`player_roll`:
    whether the roll of 0..9 follows a damaging arrow on it)."""
    cursor = FIRE_CASES[case]
    name, at, (lf, pw, dg), con, t_at, weapon = FIRE_TARGETS.get(case, FIRE_TARGETS["EE"])
    # The cursor left on the player's own square aims one square south.
    aim = (cursor[0], cursor[1] + 1) if cursor == t_at else cursor
    start = dict(zip(v["watch"], v["start"]))
    d = Draws([x["raw"] for x in v["draws"]])
    t = fighter("T", t_at, bow(), None, 0, start["F5A2"], 40)
    t["missile"] = start["F5A9"]
    ee = fighter(name, at, weapon, None, 0, start[lf], con)
    ee["power"], ee["dodge"] = start[pw], start[dg]
    sim = Sim.__new__(Sim)
    sim.d, sim.notes, sim.reach, sim.obstacles = d, [], reach, set()
    sim.counts = {k: 0 for k in ("shots", "dodge rolls", "dodges", "arrow hits", "damaging", "armor checks",
                                 "weapon breaks", "gone", "stopped", "stopped arrows")}
    sim.shot_starts, sim.after_shots, sim.dead = [], set(), False
    sim.t, sim.ee, sim.ff = ee, t, None  # the target is sim.t
    # Combat 7 after a damaging arrow from the player: one roll of 0..9
    # every time (10.24: 44 damaging arrows, second hits included; with a
    # roll only while EE is still an aggressive enemy, as for the player's
    # blows, 4 runs fail). EE's class byte is not watched, so what the roll
    # decides is not checked here.
    # `cls` (rr31, capture.md 10.35): EE's class set before the run; its
    # class byte ($E1A7: bit 7 brave, bits 4..6 the class) then follows
    # `arrow_rule` after each damaging arrow, the roll taken for the
    # smartness check.
    state = {"cls": cls, "rolls": []}

    def after_hit(f):
        if f is ee and (kill_roll or f["life"] > 0) and (player_roll or name == "EE"):
            c = state["cls"]
            # `arrow_roll` (rr31): when the roll of 0..9 is drawn: always,
            # only while the target is aggressive (before any change), or
            # only when combat 7's first two rules (friend to neutral,
            # peaceful to aggressive) don't apply.
            if name != "EE":
                # A player (combat 7): the roll only at Wisdom 6..14.
                take = 6 <= wis <= 14 or arrow_roll == "always"
            elif c is None or arrow_roll == "always":
                take = True
            elif arrow_roll == "aggressive":
                take = bool(c & 4)
            elif arrow_roll == "no-change":
                take = (c & 3) != 3 and bool(c & 4)
            else:  # "smart": as no-change, and only at Wisdom 6..14
                take = (c & 3) != 3 and bool(c & 4) and 6 <= wis <= 14
            r = d.take(10) if take else None
            state["rolls"].append(r)
            if cls is not None and f["life"] > 0 and arrow_rule == "sect7":
                state["cls"] = arrow_class(c, wis, 9 if r is None else r)
    sim.after_hit = after_hit
    moves = start["719A"]
    vals = {lf: [start[lf]], pw: [start[pw]], dg: [start[dg]], "F5A9": [start["F5A9"]], "719A": [moves]}
    if cls is not None:
        vals["E1A7"] = [start["E1A7"]]

    def push():
        # Every change, in order, as the watch sees them.
        now = [(lf, ee["life"]), (pw, ee["power"]), (dg, ee["dodge"]), ("F5A9", t["missile"])]
        if cls is not None:
            # Bit 7 brave and bits 0..3 the Speed kept (capture.md 7's table).
            now.append(("E1A7", (start["E1A7"] & 0x8F) | state["cls"] << 4))
        for k, val in now:
            if vals[k][-1] != val:
                vals[k].append(val)
    sim.record = push
    sim.round_end = None
    sim.incomplete = False
    try:
        try:
            sim.fire(t, moves, aim)
        except IndexError:
            raise Out
    except Out:
        if sim.dead:
            try:
                d.take(16)
                d.take(100)
                sim.round_end = d.i
            except IndexError:
                # The firing ended with the death; only kill-e5 checks
                # the round's end after it.
                sim.notes.append("out of draws for the round's end")
                sim.incomplete = case == "kill-e5"
        else:
            sim.notes.append("out of draws")
            sim.incomplete = True
    push()
    # The firing spends the moves: the byte ends at 0 (when it was not 0
    # already, and only when the firing was seen to its end).
    if (sim.dead or not sim.incomplete) and vals["719A"][-1] != 0:
        vals["719A"].append(0)
    if cls is not None:
        sim.notes.append(f"rolls {state['rolls']} class {cls} to {state['cls']}")
        sim.counts[f"class {cls} to {state['cls']}"] = 1
    if not d.raws or not sim.shot_starts:
        sim.incomplete = True
    return vals, sim.shot_starts, "; ".join(sim.notes), sim.counts, sim.round_end, sim.incomplete


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("runs")
    ap.add_argument("--case", default="armed", choices=sorted(CASES) + sorted(PLAYER_CASES) + sorted(FIRE_CASES))
    ap.add_argument("--reach", default="sixteenths", choices=sorted(REACH))
    ap.add_argument("--still-rule", default="pass4", choices=["pass4", "fit"],
                    help="a Speed 0 creature's turn: the researcher's (pass 4) or 10.14.10's fit")
    ap.add_argument("--kill-roll", default="yes", choices=["yes", "no"],
                    help="kill-e5: the roll of 0..9 after the player's arrow that kills")
    ap.add_argument("--player-roll", default="yes", choices=["yes", "no"],
                    help="fire-u: the roll of 0..9 after the player's arrow that damages a player")
    ap.add_argument("--still-first", type=int, default=1,
                    help="a Speed 0 fighter's blows: combat 3.1's first term when the full moves are 0")
    ap.add_argument("--cls", type=int, default=None,
                    help="fire cases: EE's class set before the run (alignment + 4 if aggressive); "
                         "its class byte E1A7 is then predicted by combat 7 after each damaging arrow")
    ap.add_argument("--wis", type=int, default=13, help="fire cases with --cls: EE's Wisdom")
    ap.add_argument("--arrow-roll", default="smart", choices=["always", "aggressive", "no-change", "smart"],
                    help="--cls: when the roll of 0..9 follows a damaging arrow (combat 7: smart)")
    ap.add_argument("--arrow-rule", default="sect7", choices=["sect7", "none"],
                    help="--cls: the class change after a damaging arrow: combat 7's, or none")
    ap.add_argument("--build-round", default="zero", choices=["down", "zero"],
                    help="combat 4.1.2: a negative Build x P / 30 rounded down or toward zero (the spec's)")
    ap.add_argument("-v", action="store_true")
    a = ap.parse_args()
    BUILD_ROUND["trunc"] = a.build_round == "zero"
    right = wrong = incomplete = 0
    totals = {}

    def unfinished(v, note):
        # Not a pass: the run ended before the case could be checked
        # through (no draws, or out of draws mid-attack or mid-firing).
        nonlocal incomplete
        incomplete += 1
        print(f"run {v['run']}: incomplete {note}")

    for text in open(a.runs, encoding="utf-8"):
        v = json.loads(text)
        if a.case in FIRE_CASES:
            pred, starts, note, counts, end, short = fire_check(v, a.case, REACH[a.reach], a.kill_roll == "yes",
                                                         a.player_roll == "yes", a.cls, a.wis, a.arrow_rule,
                                                         a.arrow_roll)
            seen = observed(v)
            # EE's own turn follows (healing, drift): compare the start; the
            # class byte in full (nothing else changes it in these runs).
            bad = [f"{k} predicted {p} seen {seen[k]}" for k, p in pred.items()
                   if seen[k][: len(p)] != p or (k == "E1A7" and seen[k] != p)]
            times = draw_times(v["draws"])
            writes = [c["t"] for c in v["changes"] if c["addr"] == "B799"]
            for k, i in enumerate(starts):
                if k < len(writes) and i < len(times) and not (
                        writes[k] - SAMPLE <= times[i] and (i == 0 or times[i - 1] < writes[k])):
                    bad.append(f"shot {k} starts at draw {i} ({times[i]}), the byte changes at {writes[k]}")
            if len(writes) < len(starts) - 1:
                bad.append(f"{len(starts)} shots predicted, the shots-left byte written {len(writes)} times")
            if end is not None:
                # After a kill: the round's end takes the draws up to T's
                # next turn, whose bar fills before its next draw.
                counts["kills"] = 1
                fill = next((c["t"] for c in v["changes"] if c["addr"] == "719A" and c["to"] > 0), None)
                if fill is None or end < 1 or end > len(times) or times[end - 1] > fill or (
                        end < len(times) and times[end] < fill - SAMPLE):
                    bad.append(f"after the kill: the round's end ends at draw {end}, the bar fills at {fill}, "
                               f"draws at {times[max(0, end - 2):end + 2]}")
            if short and not bad:
                unfinished(v, note)
                continue
            ok = not bad
            right += ok
            wrong += not ok
            for k, c in counts.items():
                totals[k] = totals.get(k, 0) + c
            if a.v or not ok:
                print(f"run {v['run']}: {'ok ' if ok else 'BAD'} {note}; seen {dict((k, seen[k]) for k in pred)}")
                for b in bad:
                    print("   ", b)
            continue
        if a.case in PLAYER_CASES:
            pred, note, counts = player_check(v, a.case)
            if pred is None:
                unfinished(v, note)
                continue
            seen = observed(v)
            # Slot 0's own turn may follow (healing, Power drift).
            bad = [f"{k} predicted {p} seen {seen[k]}" for k, p in pred.items() if seen[k][: len(p)] != p]
            ok = not bad
            right += ok
            wrong += not ok
            for k, c in counts.items():
                totals[k] = totals.get(k, 0) + c
            if a.v or not ok:
                print(f"run {v['run']}: {'ok ' if ok else 'BAD'} {note}; seen {dict((k, seen[k]) for k in pred)}")
                for b in bad:
                    print("   ", b)
            continue
        d = Draws([x["raw"] for x in v["draws"]])
        sim = Sim(d, a.case, v["start"], v["watch"], REACH[a.reach], a.still_rule, a.still_first)
        sim.run()
        if sim.d.i == 0:
            unfinished(v, f"no draws played ({len(d.raws)} stored)")
            continue
        seen = observed(v)
        bad = []
        # The blows-left byte ($B799) at each attack's start: written with
        # the attack's blows (capture.md 10.35), from 0.
        if not CASES[a.case]["ew"] or "range" not in CASES[a.case]["ew"]:
            firsts = [c["to"] for c in v["changes"] if c["addr"] == "B799" and c["from"] == 0
                      and c["t"] not in banked_times(v)]
            n = min(len(firsts), len(sim.attack_blows))
            if firsts[:n] != sim.attack_blows[:n]:
                bad.append(f"attacks' blows predicted {sim.attack_blows} the byte's first values {firsts}")
        # Each shot starts with the bow's break roll, as the shots-left byte
        # ($B799) is written. The byte is read every 20,000 instructions, so
        # the shot's first draw falls within the sample before the change.
        times = draw_times(v["draws"])
        banked = banked_times(v)
        writes = [c["t"] for c in v["changes"] if c["addr"] == "B799" and c["t"] not in banked]
        for k, i in enumerate(sim.shot_starts):
            if k < len(writes) and i < len(times):
                if not (writes[k] - SAMPLE <= times[i] and (i == 0 or times[i - 1] < writes[k])):
                    bad.append(f"shot {k} starts at draw {i} ({times[i]}), the byte changes at {writes[k]}")
        # T's idle moves come as its bar drains, each after a pause of
        # about 1.9 million instructions; every other draw of these cases
        # comes within a million of the one before, but for the first draw
        # after an arrow's flight.
        if CASES[a.case]["gaps"]:
            idle = set(sim.idle_draws)
            for i in range(1, min(d.i, len(times))):
                slow = times[i] - times[i - 1] > 1_000_000
                if slow != (i in idle) and not (slow and i in sim.after_shots):
                    bad.append(f"draw {i} at {times[i]}: {'a pause' if slow else 'no pause'} before it, "
                               f"{'an idle move' if i in idle else 'not an idle move'} by the rules")
                    break
        for addr, pred in sim.vals.items():
            if addr not in seen:
                continue
            got = seen[addr]
            n = min(len(got), len(pred))
            # The run may end a write or two before the draws do.
            # After a death the game resets the records (its death screen).
            if got[:n] != pred[:n] or (len(got) > len(pred) and not sim.dead) or len(pred) - len(got) > 2:
                bad.append(f"{addr} predicted {pred} seen {got}")
        ok = not bad
        right += ok
        wrong += not ok
        for k, c in sim.counts.items():
            totals[k] = totals.get(k, 0) + c
        if a.v or not ok:
            print(f"run {v['run']}: {'ok ' if ok else 'BAD'} draws {d.i} of {len(d.raws)}; {'; '.join(sim.notes)}")
            for b in bad:
                print("   ", b)
    print(f"{a.case}: {right} runs right, {wrong} wrong, {incomplete} incomplete; " + ", ".join(f"{k} {c}" for k, c in totals.items() if c))


if __name__ == "__main__":
    main()
