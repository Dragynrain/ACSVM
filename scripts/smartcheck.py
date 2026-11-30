#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks a creature's first decision against the clean-room researcher's
rule (random-rolls fourth pass; docs/capture.md 10.53), roll by roll, from
`acs-capture run mem --set-random-state --draws` runs started just after the
creature's top-of-turn die (its turn byte `$71FA` already its own).

The rule checked (magic 6.1, 6.2, creatures 2.7, 6.5): at the turn's first
decision, a fighter of any alignment takes the attack test's smartness check
(a roll of 0 to 9, passed below Wisdom - 5; none drawn below Wisdom 6 or
above 14, failed or passed): passed with a foe goal, it casts a hurtful spell
(Power at least Wisdom) or else uses a hurtful item (Power above half the
Wisdom). Unless that cast or used, a friend or enemy (fighter or slinker)
takes the help test's check: passed with a goal on its side, a helpful
spell. A cast ends the turn; a use costs 2 moves and the turn goes on with
steps, never another check. Each step choice draws a roll of 0 to 2 for each
open square beside it (south, north, east, west) and takes the lowest 3 x
steps to the goal + 5 x cost + 4 x roll (creaturecheck.py's costs; an exit 4
on the turn's first step, which after a use is not the first, else 3 for a
fighter and 1 for a slinker). A step choice made with no moves left onto an
ordinary square is cancelled: no step, one idle move (Life Force +1 below
Constitution, no draw), the turn over.

When the creature is the round's last (`--last`, the default), the draws
before the turn byte next changes must be the creature's, then the round's
end (a slot roll of 0 to 15 and the room's percentile roll; no random
creature in our rooms) and the next player's die: their count is checked
too, so a draw too many or too few anywhere shows.

    python scripts/smartcheck.py RUNS.jsonl --type fighter-enemy --wis 10 --owns spell- [-v]
    python scripts/smartcheck.py RUNS.jsonl --type slinker-neutral --wis 3 --con 20 --goal none
    python scripts/smartcheck.py RUNS.jsonl --type fighter-enemy --wis 10 --owns item- --exit 7,5
    python scripts/smartcheck.py RUNS.jsonl --type slinker-enemy --wis 20 --turns --others 1 [-v]

`--turns` checks nothing: it tallies each of the slot's turns in runs of
several turns (a caster of Wisdom 20, no draws to line up) by the Life
Force changes inside the turn (the player's, its own, the `--others`
slots') and whether it stepped.

`--owns` takes `spell-` (Life Force -5), `spell+` (+5) and `item-` (-3),
comma-separated. `--goal` is `player` (default), `none` (it steers by its
own start square) or a slot number. `--checks` and `--exit-after-use` give
the alternatives the capture is meant to tell apart.
"""
import argparse
import json

DIRS = [(0, 1), (0, -1), (1, 0), (-1, 0)]  # S, N, E, W
INSIDE = (1, 13, 1, 8)
FLOOR, STOOD, GOAL = 2, 4, 1
EXIT_FIRST = 4
EXIT_COST = {"slinker": 1, "fighter": 3}
LF_MASK = 0x3F


def slot_base(s):
    return 0xE1A3 + 37 * s


def hx(a):
    return f"{a:04X}"


def raws_of(run):
    """The draws' raw numbers and times: each draw stores the state twice,
    (state XOR line), then raw = that x 69 + 131 (creaturecheck.py)."""
    s = run["draws"]
    out, i = [], 0
    while i + 1 < len(s):
        if (s[i]["raw"] * 69 + 131) & 0xFF == s[i + 1]["raw"]:
            out.append((s[i + 1]["t"], s[i + 1]["raw"]))
            i += 2
        else:
            i += 1
    return out


class Draws:
    def __init__(self, raws):
        self.raws = raws
        self.i = 0

    def take(self, n):
        while True:
            if self.i >= len(self.raws):
                raise IndexError("ran out of draws")
            raw = self.raws[self.i]
            self.i += 1
            r = raw // (256 // n)
            if r < n:
                return r


class Timeline:
    def __init__(self, run):
        self.start = dict(zip(run["watch"], run["start"]))
        self.ch = {}
        for c in run["changes"]:
            self.ch.setdefault(c["addr"], []).append((c["t"], c["to"]))

    def at(self, addr, t):
        v = self.start.get(addr)
        for tt, val in self.ch.get(addr, []):
            if tt > t:
                break
            v = val
        return v


def dist(a, b):
    return abs(a[0] - b[0]) + abs(a[1] - b[1])


def simulate(a, draws, me, moves, power, lf, player, others, goal):
    """The creature's turn from its first decision. Returns what it did."""
    kind, align = a.type.split("-")
    out = {"checks": [], "action": None, "path": [], "through": False, "idle_heal": 0}
    wis = a.wis

    def check():
        if wis < 6:
            return False
        if wis > 14:
            return True
        r = draws.take(10)
        out["checks"].append(r)
        return r < wis - 5

    goal_sq, goal_side = goal
    acted = False
    if a.checks == "spec":
        attack = kind == "fighter"
        helps = align in ("friend", "enemy")
    elif a.checks == "one":  # one check for every friend or enemy, none else
        attack = kind == "fighter" and align in ("friend", "enemy")
        helps = False
    else:  # "friend-enemy-help": only the help test, fighters included
        attack, helps = False, align in ("friend", "enemy")
    if attack:
        passed = check()
        if passed and goal_side == "foe":
            if power >= wis and "spell-" in a.owns:
                out["action"] = "cast-"
                return out
            if power * 2 > wis and "item-" in a.owns:
                out["action"] = "use-"
                moves -= 2
                acted = True
    if not acted and helps:
        passed = check()
        if passed and goal_side == "ally":
            if power >= wis and "spell+" in a.owns:
                out["action"] = "cast+"
                return out
    if acted and moves <= 0:
        return out
    first = not acted or a.exit_after_use == "first"
    stood = {me}
    target = goal_sq if goal_sq is not None else me
    while True:
        best = None
        for d in DIRS:
            sq = (me[0] + d[0], me[1] + d[1])
            x0, x1, y0, y1 = INSIDE
            inside = x0 <= sq[0] <= x1 and y0 <= sq[1] <= y1
            if not (inside or sq in a.exits) or sq == player or sq in others:
                continue
            r = draws.take(3)
            if sq in a.exits:
                cost = EXIT_FIRST if first else EXIT_COST[kind]
            elif goal_sq is not None and sq == goal_sq:
                cost = GOAL
            elif sq in stood:
                cost = STOOD
            else:
                cost = FLOOR
            score = 3 * dist(sq, target) + 5 * cost + 4 * r
            if best is None or score < best[0]:
                best = (score, sq, cost)
        first = False
        if best is None:
            break
        if moves <= 0 and best[2] in (FLOOR, STOOD):
            # Cancelled: one idle move, the turn over.
            if lf < a.con:
                out["idle_heal"] = 1
            break
        me = best[1]
        stood.add(me)
        out["path"].append(me)
        moves -= 1
        if me in a.exits:
            out["through"] = True
            break
        if moves <= 0:
            break
    return out


def turns(a):
    """Each turn of creature slot `--slot` in runs started anywhere (the
    Wisdom 20 casters, no draws to align): the Life Force change, within the
    turn, of the player and of each slot in `--others`, and the squares it
    stepped to. Counts the turns by their changes."""
    me = 16 + a.slot
    slots = [a.slot] + [int(s) for s in a.others.split(",") if s and int(s) != a.slot]
    watched = [("T", "F5A2")] + [(f"s{s}", hx(slot_base(s) + 3)) for s in slots]
    sq = (hx(slot_base(a.slot) + 13), hx(slot_base(a.slot) + 14))
    tally = {}
    n_turns = 0
    for line in open(a.runs, encoding="utf-8"):
        run = json.loads(line)
        tl = Timeline(run)
        marks = [(0, tl.start["71FA"])] + tl.ch.get("71FA", [])
        rows = []
        for k, (t0, who) in enumerate(marks):
            if who != me or k + 1 >= len(marks):
                continue
            t1 = marks[k + 1][0]
            # The next turn's bar refill (and its die) can come before the
            # turn byte changes: read up to the first refill.
            t1 = min([t for t, v in tl.ch.get("719A", []) if t0 < t < t1 and v > tl.at("719A", t - 1)] + [t1])
            deltas = []
            for name, addr in watched:
                d = (tl.at(addr, t1 - 1) & LF_MASK) - (tl.at(addr, t0) & LF_MASK)
                if d:
                    deltas.append(f"{name} {d:+d}")
            steps = sorted({(tl.at(sq[0], t), tl.at(sq[1], t)) for t, _ in
                            tl.ch.get(sq[0], []) + tl.ch.get(sq[1], []) if t0 < t < t1})
            key = ", ".join(deltas) or "no change"
            key += "; stepped" if steps else "; no step"
            tally[key] = tally.get(key, 0) + 1
            n_turns += 1
            rows.append(f"  t {t0:>9}: {key}")
        if a.v:
            print(f"run {run['run']} (state {run.get('state')}):")
            print("\n".join(rows))
    print(f"{n_turns} turns of slot {a.slot}:")
    for k, v in sorted(tally.items(), key=lambda kv: -kv[1]):
        print(f"  {v:>4}  {k}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("runs")
    ap.add_argument("--type", required=True,
                    help="fighter-enemy, slinker-friend, fighter-neutral, ...")
    ap.add_argument("--wis", type=int, required=True)
    ap.add_argument("--con", type=int, default=20)
    ap.add_argument("--owns", default="")
    ap.add_argument("--goal", default="player")
    ap.add_argument("--goal-side", choices=["foe", "ally", "none"])
    ap.add_argument("--slot", type=int, default=0)
    ap.add_argument("--others", default="", help="other slots, comma-separated (squares closed)")
    ap.add_argument("--exit", action="append", default=[], help="X,Y of an exit (byte squares)")
    ap.add_argument("--exit-after-use", choices=["later", "first"], default="later")
    ap.add_argument("--checks", choices=["spec", "one", "friend-enemy-help"], default="spec")
    ap.add_argument("--last", action=argparse.BooleanOptionalAction, default=True)
    ap.add_argument("--turns", action="store_true",
                    help="no check: list each of the slot's turns, Life Force changes and steps")
    ap.add_argument("-v", action="store_true")
    a = ap.parse_args()
    if a.turns:
        return turns(a)
    a.owns = set(x for x in a.owns.split(",") if x)
    a.exits = [tuple(int(v) for v in e.split(",")) for e in a.exit]
    kind, align = a.type.split("-")
    base = slot_base(a.slot)
    sq_x, sq_y, lf_a, pow_a = hx(base + 13), hx(base + 14), hx(base + 3), hx(base + 5)
    others = [int(s) for s in a.others.split(",") if s]
    if a.goal == "none":
        goal_side = "none"
    elif a.goal == "player":
        goal_side = a.goal_side or ("ally" if align == "friend" else "foe")
    else:
        goal_side = a.goal_side or "ally"
    right = wrong = incomplete = 0
    acts = {}
    for line in open(a.runs, encoding="utf-8"):
        run = json.loads(line)
        tl = Timeline(run)
        mover = tl.start["71FA"]
        t_end = next((t for t, v in tl.ch.get("71FA", []) if v != mover), None)
        if t_end is None:
            incomplete += 1
            continue
        me = (tl.start[sq_x], tl.start[sq_y])
        player = (tl.start["F5AC"], tl.start["F5AD"])
        osq = [(tl.start[hx(slot_base(s) + 13)], tl.start[hx(slot_base(s) + 14)]) for s in others]
        if a.goal == "player":
            goal = (player, goal_side)
        elif a.goal == "none":
            goal = (None, "none")
        else:
            gs = int(a.goal)
            goal = ((tl.start[hx(slot_base(gs) + 13)], tl.start[hx(slot_base(gs) + 14)]), goal_side)
        lf0 = tl.start[lf_a] & LF_MASK
        raws = raws_of(run)
        d = Draws([r for _, r in raws])
        try:
            p = simulate(a, d, me, tl.start["719A"], tl.start[pow_a], lf0, player, osq, goal)
            used = d.i
            count_ok = True
            if a.last:
                d.take(16)  # the round's slot roll
                d.take(100)  # the room's percentile roll
                d.take(6)  # the next player's die
                # Through a door the turn byte reads 0 for a while (the
                # round's end draws come then): count up to the next mover.
                t_next = next((t for t, v in tl.ch.get("71FA", []) if v not in (mover, 0)), None)
                if t_next is None:
                    raise IndexError("no next mover")
                before = sum(1 for t, _ in raws if t < t_next)
                count_ok = d.i == before
        except IndexError:
            # Out of draws: wrong when the log goes on to the next mover
            # (the rule wanted more draws than the turn took), else the
            # log is too short to tell.
            if any(v not in (mover, 0) for _, v in tl.ch.get("71FA", [])):
                wrong += 1
                if a.v:
                    print(f"run {run['run']} state {run.get('state')}: more draws wanted than taken  WRONG")
            else:
                incomplete += 1
            continue
        # What it did, inside its turn.
        path = []
        last = me
        through = False
        room0 = tl.start.get(hx(base + 16))
        for t, sq in sorted([(t, ("x", v)) for t, v in tl.ch.get(sq_x, [])]
                            + [(t, ("y", v)) for t, v in tl.ch.get(sq_y, [])]):
            if t >= t_end:
                break
            if room0 is not None and tl.at(hx(base + 16), t) != room0:
                through = True
                break
            cur = (tl.at(sq_x, t), tl.at(sq_y, t))
            x0, x1, y0, y1 = INSIDE
            if cur != last and x0 <= cur[0] <= x1 and y0 <= cur[1] <= y1 and cur not in a.exits:
                path.append(cur)
                last = cur
        if room0 is not None and tl.at(hx(base + 16), t_end - 1) != room0:
            through = True
        # Life Force read before the next turn's bar refills (the next
        # player's die may heal it before the turn byte changes).
        t_cut = next((t for t, v in tl.ch.get("719A", []) if v > tl.at("719A", t - 1)), t_end)
        t_cut = min(t_cut, t_end)
        t_lf0, t_lf1 = tl.start["F5A2"] & LF_MASK, tl.at("F5A2", t_cut - 1) & LF_MASK
        dt = t_lf1 - t_lf0
        g_lf = None
        if a.goal not in ("player", "none"):
            ga = hx(slot_base(int(a.goal)) + 3)
            g_lf = (tl.at(ga, t_cut - 1) & LF_MASK) - (tl.start[ga] & LF_MASK)
        my_lf = (tl.at(lf_a, t_cut - 1) & LF_MASK) - lf0
        seen = None
        if dt == -5:
            seen = "cast-"
        elif dt == -3:
            seen = "use-"
        elif dt == 5 or g_lf == 5:
            seen = "cast+"
        pred_path = [s for s in p["path"] if s not in a.exits]
        ok = (seen == p["action"] and path == pred_path and through == p["through"]
              and my_lf == p["idle_heal"] and count_ok)
        key = f"{p['action']}{' through' if p['through'] else ''}{' idle' if not p['path'] and not p['action'] else ''}"
        acts[key] = acts.get(key, 0) + 1
        if ok:
            right += 1
        else:
            wrong += 1
        if a.v or not ok:
            print(f"run {run['run']} state {run.get('state')}: checks {p['checks']} "
                  f"predicted {p['action']} {p['path']}{' through' if p['through'] else ''} heal {p['idle_heal']} "
                  f"({used} draws); seen {seen} {path}{' through' if through else ''} own LF {my_lf:+d}"
                  f"{'' if count_ok else ' DRAW COUNT DIFFERS'}{'' if ok else '  WRONG'}")
    print(f"{right} right, {wrong} wrong, {incomplete} incomplete; predicted actions "
          f"{dict(sorted(acts.items(), key=lambda kv: str(kv[0])))}")


if __name__ == "__main__":
    main()
