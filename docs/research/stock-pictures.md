# Research brief: stock pictures

A request to the project's clean-room researcher (docs/research/README.md).
Licensed CC BY 4.0. Status: pass 1 done 2026-11-30; the two remake maps
updated from it (end of "Findings"). No second pass for now.

## Why

A remake (docs/sharing.md 5 and 5.1) swaps every builder-set (stock)
picture in a fan adventure for one of our kit's and keeps the author's
own. Which pictures are stock is decided by the author's word or, when
they don't remember, by the picture also appearing in other authors'
adventures (sharing.md 4). For RoePipi's two *Coco's Adventures* disks
(Amiga, docs/provenance.md) that test has run out: the corpus holds only
one other author's Amiga adventure (Kingmaker), and the C64 corpus can't
help because the Amiga builder sets were redrawn. So we don't know
whether pictures 1 to 13 and 15 of *Coco's Adventures* (a terrain row:
floors, walls, a fence, brick walls, a table, a pedestal, a car, stairs)
are the author's or the spy and mystery set's. If they are stock, the
remake needs kit pictures it doesn't have yet (a car, stairs up, a curb,
a fence).

Only EA's own builder sets can settle it, and implementers may not open
them (CLAUDE.md; README 4 rule 4). The answer we need is a list of
picture numbers, nothing of the pictures themselves.

## What we ask

For the Amiga version, in plain language. The adventures are
`Coco_Eng.adf` and `Coco95_Eng.adf` in
`D:\Projects\ACSVM-research\corpus\amiga\roepipi\` (fan disks, fine to
read; picture numbers count as `acs dump` and the draft maps beside them
do, `Coco_Eng.map.toml` and `Coco95_Eng.map.toml`).

1. **Coco_Eng pictures 1 to 13 and 15.** For each: is it a picture of
   one of EA's Amiga builder sets (fantasy, spy and mystery, science
   fiction), unchanged, or changed from one (recoloured, edited; this
   still counts as stock, sharing.md 3), or found in none? Name the set
   for each match.
2. **The rest of both disks.** The same answer for every other picture
   of both adventures, so the two maps can be checked whole. Already
   judged stock by the Kingmaker comparison: Coco_Eng 14 and 18 (a door)
   and Coco95 76 (a figure); the draft maps list the others as the
   author's own or as unused stock.
3. **Stock names and ratings.** Are any of the two adventures' thing or
   creature names, with their ratings, a builder set's? Name the things
   and creatures by their number and name in the adventure.

Enough for a first pass: item 1. Answers are picture numbers, set names
and yes / changed / no only: no picture data, pixel counts, hashes or
descriptions of a stock picture beyond what the adventure's own picture
shows.

## How the answers come back

As docs/research/README.md 3 and 4: `findings.md` in plain language
only. The implementer side updates the local maps from it; nothing from
the builder sets reaches the repository.

## Inputs

None copied: the two fan disks and their draft maps are read in place
(above). EA's Amiga files are those of README 4 rule 4, and the Amiga
copies in the rpgcodex collection's `00 Main Master Disks` folder.
Where the builder sets sit on EA's disks is for the researcher to find.

## Findings

Pass 1 (2026-11-30, in `ACSVM-research/research/stock-pictures/findings.md`):

- Both disks were started from the **fantasy** set, not spy and mystery
  (a theme setting is the likely source of that note).
- Coco_Eng 1 to 13 and 15 are the author's own: in no set. The remake
  needs no car, stairs up, curb or fence.
- Stock on Coco_Eng: the door (14, 18), and a wall (19) and a floor (27)
  with small edits, now mapped to `room_castlestone` and
  `room_roomfloor`; on both disks, the set's creature row, unused in play
  and dropped. Coco95 76 (the guard figure) and 102 are the author's
  own, not stock as the draft had them.
- No creature carries a set's name with its ratings; the few shared
  thing names are generic (GOLD, STORE, EMPTY FLOOR, WALL, RID ROOM
  SPACE), and their weights and costs were not compared.

With the maps updated, both disks remake on the fantasy kit with no gap
(Coco_Eng: 4 pictures swapped, 39 dropped; Coco95: none swapped, 30
dropped). A next pass, if wanted: where a thing's weight and cost sit in
the Amiga file, to finish the generic things.
