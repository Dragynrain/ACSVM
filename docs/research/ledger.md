# Research ledger

The state of every clean-room research pass, kept by the integration
orchestrator (`/integrate`, docs/research/README.md 7). One row per
pass; only the orchestrator edits this file, the maintainer may edit it
at any time (to unblock an escalation, set a stage back, or stop a
topic). Licensed CC BY 4.0.

daily cap: 3 passes closed per day

## Passes

| Topic | Pass | Stage | Note |
| --- | --- | --- | --- |
| random-rolls | 1-3 | closed | |
| turn-order | 1 | closed | next: the round a player misses after coming in at the map visit's end, a player's death |
| combat | 1-3 | closed | next: the player's attempt to fire, a Speed 0 friend's turn, the dropped treasure's square |
| stores | 1 | closed | next: map stores, saving the stock, the hang with a store and a disappearing bow |
| characters | 1 | closed | next: Retire, another adventure's player, name entry, creatures catching up |
| encounters | 1 | closed | next: no research pass; capture work listed in the brief (a real second player joining, players in several areas, a death, save and retire inside, all slots in use, a creature walking out, a killed copy's drop) |
| turn-order | 2 | closed | next: no research pass; the restore point and declining are captured and in the engine (capture.md 10.25, 10.28); captures of ours can settle room-to-room moves, doors ending the turn, and the two carried-moves [unknown]s (brief, second pass) |
| combat | 4 | closed | next: no research pass; capture work listed in the brief (what the 0..9 roll decides, a late-arriving player, a weapon breaking mid-attack, a foe beside an archer, drop edge cases, gifts) |
| stores | 2 | closed | next: none planned; saving the stock (2.8) is a capture job; area items now in the model (0fabf93) |
| characters | 2 | closed | next: no research pass; capture work: destroy in a room by kind, disk identity, a full roster, a real absence. Retire and the catch-up now in the engine (e0d267e, 0fabf93) |
| random-rolls | 4 | closed | next: no research pass; capture work first: `fn` (spell numbers swapped, two hurtful spells), the exit cost after readying, a thief casting |
| stock-pictures | 1 | closed | which pictures of the two Coco's Adventures disks are Amiga builder-set stock (sharing.md 5); not a rules topic: its findings update the local remake maps, nothing goes to the spec or engine; asked by the maintainer |

## Log

Newest first. One line per step: date, topic, pass, step, outcome.

- 2026-11-30: random-rolls, 4, committed (5f36073); brief-writer closed the pass; no fifth pass planned (the open points are capture jobs first). Digest: 1 pass closed (random-rolls 4, items 19-21 confirmed and in the engine), stock-pictures 1 closed, nothing escalated or running.
- 2026-11-30: random-rolls, 4, checker, all 10 checks PASS after the maintainer's re-record of the Rivers of Light save (seed 36, 3,876 commands, round 562; the checker's first corpus command hit the hook on its own $ and was rerun without it).
- 2026-11-30: random-rolls, 4, engine-implementer, ai.rs (checks by the table at the first decision, slinker enemies help, one goal a turn, no drop or readying after a cast or use, exit cost 4 only at the first decision), tests in magic.rs, duel and magic traces blessed; `two_players_finish_rivers_of_light` fails (replay diverged); escalated, nothing committed.
- 2026-11-30: random-rolls, 4, spec-writer, magic 6.1-6.3 and 6.5, creatures 2.7, 6.5, 6.6, 7.2, 8.1.2, combat 6.2; three engine changes marked; `fn` left [unknown]; engine-implementer started.
- 2026-11-30: random-rolls, 4, capture-confirmer, items 19-21 confirmed (capture.md 10.53, rr48; 1,536/1,536 for 19); engine differs in three places (the check's draws, slinker enemies helping, the first-step exit cost after a use); one fighter-neutral case (`fn`) left [unknown]; spec-writer started.
- 2026-11-30: random-rolls, 4, findings-reviewer, PASS (items 19-21 answered; 21's slinker enemy traced only); capture-confirmer started.
- 2026-11-30: random-rolls, 4, research, done (status file); findings-reviewer started.
- 2026-11-20: capture backlog, ours (no research pass): capture.md 10.50 (fighter friends' and neutrals' goals among individuals, rr47: 6.2's rank plus steps with 6.3's rows fitted every run of 17 cases, 544 runs, ties to the first looked at whatever the rank; a fighter enemy takes a neutral or thief over an exit, 64 of 64); creatures 6.2, 6.4 and "Captures needed" 4 tagged; engine agrees, golden tests added; nothing committed.

- 2026-11-20: random-rolls, 4, brief-writer, planned and queued at the maintainer's request (random-rolls-p4, items 19-21, 3 h; inputs: six Wisdom 10 snapshot pairs from rr39's `cc`, capture run rr46).

- 2026-11-16: capture backlog, fifth round (the [unknown]s swept): capture.md 10.43 (inventory, magic, stores, characters, rr39: a map drop costs a move; creatures summon at foes and friends; half power is Power above half the Wisdom, a use of two moves; a creature's moves are set before its die; owner-only weapons lost at death; friends cast) and 10.44 (creatures, encounters, combat, movement, rr40: the bump only after sharing the goal's obstacle square, 8 of 231 first turns; the rest confirmed); specs, engine and golden tests; checks all PASS, nothing ignored. Left: the [unknown]s each spec lists as not run, needing the editor or a research pass, or not worth a run.
- 2026-11-16: capture backlog, fourth round (paused for a reboot, resumed): capture.md 10.41 (creatures and movement, rr37: a random mark stays with the slot and still draws; a creature carries its moves through a door; the bump at the goal, one run) and 10.42 (magic, items, stores, characters, rr38: a summons or Add to Room with no target press lands on the setting-off thing's square; a full-region summons above cost 0 spends and rolls; value-0 things stocked, a weightless no-use weapon out of stock; a take adds the placed parameter); specs, engine and golden tests; checks all PASS, nothing ignored. Open: the bump's rate (engine often, capture 1 of 2 runs).
- 2026-11-16: capture backlog, third round: capture.md 10.39 (goals and exits, wounds and capacity, rr35: an exit costs 4 on a turn's first step choice; capacity's wound term rounds down; the moves are set after the turn-top die) and 10.40 (magic actions, spaces, winning, rr36: Kill All on its target alone; a summons made at once on the target square; a cast aims at a square; Add to Room on the target; drops on portals and stores); specs, engine and golden tests; checks all PASS, nothing ignored.
- 2026-11-15: capture backlog, second round: capture.md 10.37 (drops, gifts, the melee check, rr33: a death drop puts the gold down first, the highest thing on top; a 0-move drop doesn't ready; blows draw section 7's check as arrows do) and 10.38 (characters, the heavy take, saves, rr34: only a roster add saves, the all-dead save comes back, a take over capacity / 4 ends the turn, Destroy in a room loses only spells and weight-0 creature weapons); specs, engine and golden tests; checks all PASS. Open: a Speed 0 neutral beside a portal (golden test ignored, 10.37 item 7).
- 2026-11-15: capture backlog, first round: golden tests (f8cc023); capture.md 10.35 (combat, rr31: Speed 0 blows are 1 at Dexterity 13, 10.32's 2 a misread; a negative Build rounds toward zero; the 0..9 roll after a damaging hit is section 7's check by class) and 10.36 (encounter areas, rr32: turn order by lowest player, the door closed to creatures, an add in play saves; 10.20's `two` counts corrected); specs, engine and golden tests follow; the button starts a new cycle (save version 4); checks all PASS.
- 2026-11-15: combat, 4, brief-writer, closed; no pass 5, the rest is capture work.
- 2026-11-15 digest: closed today 2 (encounters p1, combat p4); every topic's passes are closed; nothing queued or running; all that's left is capture work, listed in each brief and rule file.
- 2026-11-15: encounters, 1, brief-writer, closed; no pass 2, the rest is capture work.
- 2026-11-15: new day; brief-writers started to close combat p4 and encounters p1.
- 2026-11-14: the capture work is done (capture.md 10.29-10.34) and in the specs and engine: the area door table and area store, readying with the last move ends the turn, one add a round; checker all PASS; committed with today's harness options and scripts.
- 2026-11-14: creatures/magic captures (10.33, rr29): readying with the last move ends the turn above Speed 0 and two adds in one round add one, both against the engine; drop-turn moves and ordinary squares hold; the extra Life Force point is the top-of-turn die; spec-writer started. All planned capture work has now run.
- 2026-11-14: encounters captures (10.34, rr30): +0x806 is the areas' door table (parameter 4 reads +0x80E) and a store in an area offers every carriable thing, both against the engine; the rest holds; spec-writer started.
- 2026-11-14: combat captures in the engine: the 0..9 roll after every damaging player arrow, the overburdened drop above half capacity (combat 7, 8.8.3; creatures 8.1.2); checker all PASS; engine and rules committed.
- 2026-11-14: combat captures (10.32, rr28): 7 of 9 agree; the 0..9 roll after an arrow damaging a player and the overburdened threshold disagree with the engine; spec-writer started. Encounters captures (10.34) started.
- 2026-11-14: stores captures (10.31, rr27): stock saved with the region (engine holds), a used-up magic item doesn't restock, a thing owned twice is offered per copy; spec-writer started. Creatures/magic captures (10.33) started.
- 2026-11-14: Destroy in a room (characters 7.5) and room doors carrying moves (creatures 2.2.4) in the engine; checks PASS but fmt, whose only flag is the stores confirmer's scenario.rs in progress; engine and rules committed, harness and capture.md wait for the captures to finish.
- 2026-11-14: turn-order captures (10.29, rr25): room doors carry the moves left like map doors (against the engine), carried moves not halved, the healing range is the last real turn start's bar; spec-writer started. Combat captures (10.32) started.
- 2026-11-14: characters captures (10.30, rr26): destroy in a room disagrees (other player present: all stays; last player: count-0 things lost), disk identity never refuses, full roster message, absence catch-up holds; spec-writer started. Stores capture (10.31) started.
- 2026-11-14: the maintainer approved all the remaining capture work, two at a time: turn-order (10.29) and characters (10.30) started; then stores, the combat, creatures/magic, encounters and characters-slot unknowns.
- 2026-11-14: SAVE GAME ends no turn, Retire with Save is a save point (creatures 2.2.7.3, capture.md 10.28) in the engine; save version 3 changed in place (never pushed); harness run mem --end-dump; checker all PASS; committed. Open: the all-dead save when the last player dies on the map and the newcomer starts there.
- 2026-11-14: capture rr24 (capture.md 10.28): SAVE GAME in the last death's round restores the save before (engine holds); Retire with Save is a third save point and SAVE GAME does not end the turn (both against the engine); spec-writer started.
- 2026-11-14: escalations, the restore point and SAVE GAME in the engine and walk mode (creatures 2.2.7), save version 3; engine choices recorded ([unknown]: a SAVE GAME in the round the last player dies, high-priority capture); checker all PASS; committed. All five escalations done.
- 2026-11-14: escalations, MODEL_VERSION 4 (catch-up: last_turn_round; encounter-area item lists at world-map +0x810, rr22 capture.md 10.26) and captures of the restore point (10.25) and catch-up N=0 (10.27) into the specs; checker all PASS; committed. Next: the restore point and SAVE GAME in the engine.
- 2026-11-14: encounters, 1, engine-implementer, no code change, 5 tests pin the captured behaviour; tests and clippy pass; committed; close tomorrow.
- 2026-11-14: encounters, 1, the World map session has closed; engine-implementer started on 59aa038's spec changes.
- 2026-11-14: escalations, the player's Fire (combat 8.8) and Retire (characters 7) in the engine and walk mode, save version 2 (a version 1 fire loads as leave_store); checker all PASS; engine choices recorded in the spec; committed.
- 2026-11-14: the maintainer approved taking on all five escalations in any order: the player's Fire and Retire (save version 1 to 2), the catch-up and area items (MODEL_VERSION 3 to 4), and capturing the restore point. No push.
- 2026-11-14 digest: combat p4 committed (48655f5) and checked; its close waits for tomorrow (daily cap of 3 reached). Nothing running. Escalations waiting: turn-order restore point; area items in the model (MODEL_VERSION); characters Retire (replay log) and catch-up (MODEL_VERSION); combat player's Fire (save command log). Encounters p1 engine step held for the World map session.
- 2026-11-14: combat, 4, checker, all PASS; rr20 fully checked (player fire sweeps strict, a 0..9 roll after each damaging arrow); commit waits for the spec-writer's last edits.
- 2026-11-14: combat, 4, engine-implementer, creature firing with no moves, the Speed 0 turn, the drop square, 5 tests; three readings sent to the spec as [unknown]; checker started.
- 2026-11-14: combat, 4, spec-writer, combat.md 2.7, 2.8, 8.1, 8.2, new 8.8; creatures.md 2.5, 2.7, 8.1.1-8.1.2; magic 5.3.1; the player's fire escalated (save command log); engine-implementer started on the rest.
- 2026-11-14 digest: closed today 3 (stores p2, turn-order p2, characters p2): cap reached, no new passes; running: combat p4 spec-writer, rr20 sweeps (fire draws, drop-thing); escalations waiting: turn-order restore point, area items in the model (MODEL_VERSION), characters Retire (replay log) and catch-up (MODEL_VERSION); encounters p1 engine step held for the World map session.
- 2026-11-14: combat, 4, capture-confirmer, items 2 and 3 confirmed, item 1 by scripts with one sub-point disagreed (capture.md 10.24); the fire draw sweeps and drop-thing still running in rr20; spec-writer started.
- 2026-11-14: characters, 2, brief-writer, closed; no pass 3. Daily cap reached (3 closed): no new passes today.
- 2026-11-14: combat, 4, capture-confirmer, cut off mid-way: items 2, 3 and most of 1 confirmed (rr20), one sub-point disagreed (choosing a bow from FIRE costs a second move; first disagreement); sweeps still queued; a second confirmer started to finish and write capture.md 10.24.
- 2026-11-14: characters, 2, checker, all PASS; committed without the combat confirmer's scripts in progress.
- 2026-11-14: characters, 2, spec gaps settled (a newcomer takes the lowest free slot); engine reuses the slot, test added; checker started.
- 2026-11-14: characters, 2, engine-implementer, names (5) and player count (6) in, adds wait for the round's end, no save or model change; spec gaps (which slot a newcomer takes) sent to the spec-writer.
- 2026-11-14: characters, 2, spec-writer, characters.md 3, 5, 6, new 7; magic 5.5; format-notes; Retire and catch-up escalated (saves, MODEL_VERSION); engine-implementer started on names and player count.
- 2026-11-14: characters, 2, capture-confirmer, items 2-5 confirmed (rr19, capture.md 10.23); item 1 partly: Destroy in a room disagreed (whole kit stays, 5 of 5), first disagreement; disk identity address had no effect; spec-writer started.
- 2026-11-14 digest: closed today 2 (stores p2, turn-order p2; cap 3); confirmed: stores p2 item 1, turn-order p2 items 1-2, encounters p1 (by the World map session); escalations: when the restored state is written (turn-order), area items in the model (MODEL_VERSION, stores); running: characters p2 and combat p4 capture-confirmers; encounters p1 engine step held while the World map session waits on the maintainer.
- 2026-11-14: turn-order, 2, brief-writer, closed; no pass 3, the rest is capture work.
- 2026-11-14: turn-order, 2, checker, all PASS but fmt, whose only flag is script.rs from the characters confirmer's edit in progress; committed without script.rs, the staged tree rebuilt and tested apart.
- 2026-11-14: encounters, 1, confirmed and specced in 59aa038 by the World map encounters research session; engine step held while that session waits on the maintainer.
- 2026-11-14: turn-order, 2, engine-implementer, visit end, map door ends the turn with moves carried, add a player after all dead (engine and viewer), 6 tests; two engine choices sent to the spec as [unknown].
- 2026-11-14: turn-order, 2, spec-writer, creatures.md 2.2.2-2.2.6, movement.md 2.3/2.6, magic.md 7.4; engine-implementer started.
- 2026-11-14: turn-order, 2, capture-confirmer, items 1 and 2 confirmed (rr18, capture.md 10.22), killed-before-its-turn and item 3 unreachable; an area creature takes map turns (agrees with encounters 6.1); escalated sub-point: when the restore state is written (unsure); spec-writer started.
- 2026-11-14: combat, 4, findings-reviewer, PASS (1 player fires only through FIRE, likely, corrects pass 1; 2 Speed 0 turn; 3 drop square, 80 of 80 in the inputs); capture-confirmer started.
- 2026-11-14: combat, 4, research done; findings-reviewer started.
- 2026-11-14: characters, 2, findings-reviewer, PASS (all five answered; the garbled name strip unsure, held out; gold for another adventure's player corrects pass 1); capture-confirmer started.
- 2026-11-14: characters, 2, research done; findings-reviewer started.
- 2026-11-14: stores, 2, brief-writer, closed; no pass 3.
- 2026-11-14: stores, 2, checker, all PASS; committed (stores files only, the staged tree rebuilt and tested apart).
- 2026-11-14: stores, 2, engine-implementer, no rules change, 3 tests pin 2.5 and 2.7; spec 2.7 wording fixed (region 0 stock is always empty); area items in the model would be a MODEL_VERSION question, left for the maintainer; checker started.
- 2026-11-14 digest: closed 0 today; confirmed: stores p2 item 1; escalations none (turn-order p2's restore-state timing is unsure and held out); running: stores p2 engine-implementer, turn-order p2 capture-confirmer; researching characters p2 and combat p4; encounters p1 on hold for the World map encounters research session.
- 2026-11-14: stores, 2, spec-writer, stores.md 2.5 ([capture], bow joins stock) and 2.7 ([research, unconfirmed]); engine-implementer started.
- 2026-11-14: stores, 2, capture-confirmer, item 1 confirmed (dead drive 8 in snapshots; bow joins stock 32/32, rr17), item 2 unreachable; harness gained a drive check; spec-writer started.
- 2026-11-14: combat, 4, brief-writer, planned and queued after a nudge (combat-p4, 3 items, 4 h).
- 2026-11-14: turn-order, 2, findings-reviewer, PASS (1 no missed round: the map door ends the turn; 2 death and F1 answered, when the restore state is written unsure; 3 lists never hold 5-15, corrects pass 1); capture-confirmer started.
- 2026-11-14: turn-order, 2, research done; findings-reviewer started.
- 2026-11-14: stores, 2, findings-reviewer, PASS (item 1 answered: a lost drive interrupt in snapshots, not a game hang; item 2 not reachable in play); capture-confirmer started.
- 2026-11-14: stores, 2, research done; findings-reviewer started.
- 2026-11-14: turn-order, 2, brief-writer, planned and queued (turn-order-p2, 3 items, 4 h).
- 2026-11-14 digest: closed 0 today; confirmed 0; escalations none; researching stores p2 and characters p2; brief-writers still on turn-order p2 and combat p4; encounters p1 on hold for the World map encounters research session.
- 2026-11-14: characters, 2, brief-writer, planned and queued (characters-p2, 5 items, 4 h).
- 2026-11-14: stores, 2, brief-writer, planned and queued (stores-p2, 2 items, 3 h).
- 2026-11-14: encounters, 1, capture-confirmer, stood down unrun: the World map encounters research session is already sweeping items 1, 2, 4 (rr15, scripts/encountercheck.py).
- 2026-11-14 digest: closed 0 today; confirmed 0; escalations none; running: encounters p1 capture-confirmer, brief-writers for turn-order p2, combat p4, stores p2, characters p2.
- 2026-11-14: turn-order, combat, stores, characters: next passes planned from their closed briefs; brief-writers started.
- 2026-11-14: encounters, 1, capture-confirmer started on items 1, 2, 4.
- 2026-11-14: ledger started from README section 5.
