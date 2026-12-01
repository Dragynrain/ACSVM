# Sharing old adventures

How an adventure made with *Adventure Construction Set* back then can
be played by people who don't have the disk, and what it takes for
ACSVM to offer one for download. Plan, policy, and the remake tool's
spec (5.1). Licensed CC BY 4.0.

## 1. What is in an adventure

An ACS adventure is one file that holds everything it uses: the world
map, regions and rooms, the things and creatures with their names and
ratings, the messages, and every picture. Music is the exception: an
adventure stores only cue numbers, and ACSVM plays its own cues for
them (client.md 6).

The pictures are the catch. ACS came with three builder sets (fantasy,
spy and mystery, science fiction) of stock pictures and stock things
and creatures. An author usually started an adventure from one, and its
pictures were copied into the adventure, where the author could keep
them, change them or draw over them. So most fan adventures are part
the author's work and part EA's: the story, map, rooms and messages are
the author's, and many of the pictures, and some names and ratings, are
EA's stock.

An author can license what they made. They can't license EA's stock
pictures, even though those pictures sit on their disk.

## 2. Playing an adventure you already have

Nothing on this page is needed for that. Open the disk image or file
and ACSVM plays it; the file never leaves your computer. HD packs
(client.md 5) can show new art over the old pictures, matched by a hash
of each picture, so a player can see stock pictures redrawn without
anyone distributing the adventure.

## 3. Three kinds of adventure

| The adventure | Can ACSVM offer it? |
| --- | --- |
| **All the author's own.** Every picture drawn by the author from a blank tile; names, ratings, text and story theirs. | Yes, with the author's permission (section 4), converted to a bundle as it stands. |
| **Built on a builder set.** The author's story, map and text, with some or all stock pictures, things or creatures. | Yes, as a remake (section 5): the author's work kept, EA's stock replaced with our own art and lists. |
| **Built on someone else's world.** Tolkien's Middle-earth, a comic's characters, a film. | No. The author can't license characters and worlds that aren't theirs, and a remake doesn't change that. |

A picture the author started from a stock picture and then changed
counts as stock: it is still derived from EA's art. Only pictures drawn
from scratch count as the author's.

## 4. Permission

An adventure is offered only with its author's written permission,
recorded in `docs/provenance.md` with where and when it was given. We
ask for:

- **A licence.** CC BY-SA 4.0, the licence of our own adventures, so
  anyone may share and change it with credit. An author who wants
  another free licence can say so, and we'll check it fits.
- **Which pictures are theirs.** The author tells us which pictures
  they drew from scratch, and which are stock or started from stock.
  When they don't remember, we treat a picture as stock if it also
  appears in other authors' adventures.
- **Credit.** How they want to be named in the bundle's byline and
  credits (content.md 2).

An author page that already lets anyone redistribute and change the
files counts as permission for the author's own work, as for RoePipi's
*Coco's Adventures* (provenance.md). It never covers the stock pictures
on the same disk.

## 5. Remakes

A remake is the author's adventure as an Extended bundle (`.advx`,
content.md 2), with EA's stock taken out and ours put in:

1. **Read the adventure** to the canonical model (`acs dump`).
2. **Swap the stock pictures.** Each stock picture is replaced by a
   picture from one of our kits that shows the same kind of thing: a
   wall for a wall, a skeleton for a skeleton. The kit's art is drawn
   fresh from a written brief of the subject, never traced from or
   checked against the stock picture (design.md, "Our own spy"). The
   author's own pictures stay as they are.
3. **Swap stock names and ratings.** A thing or creature still carrying
   a builder set's name and ratings takes our kit's, or new ones chosen
   with the author. Ones the author named and rated keep theirs.
4. **Build the bundle** with the author's credits and licence, and our
   kit's credits for the art. (`acs bundle` won't do: it takes no
   credits and only an Extended model, while `acs dump` writes a
   Classic one. `acs remake`, 5.1, does steps 2 to 4 and the picture
   check of 5 in one go.)
5. **Check it.** A remake ships only when no picture in it matches a
   stock picture, and someone has played it to the end.

The list of which stock picture becomes which kit picture is made from
local copies and stays outside the repository, with the corpus
(art/fantasy-creatures.md 1). Only the finished bundle, which holds the
author's work and ours, is published.

**What it needs.** A kit for each builder set's genre. The pirate kit
exists, and the fantasy kit (content.md 4.4), its creatures briefed in
[art/fantasy-creatures.md](art/fantasy-creatures.md), was made for the
first remakes, RoePipi's two *Coco's Adventures* disks. Steps 2 to 5
are `acs remake` (5.1); the playthrough in step 5 is still by hand.
Both disks remake on the fantasy kit with no gap (November 2026:
*Coco's Adventures* swaps four stock pictures, its doors, a wall and a
floor; *Coco's Adventures '95* swaps none, and both drop the set's
unused creature row). Both have been played to the end as remakes
(`acs play`, the walkthroughs kept beside the disks), each with the
same log as its original disk; they needed two engine choices on the
disappearing bit (movement 5.9). *Coco's Adventures '95* was played
with a tougher test character than the default, for its many fights.

**A remake looks different.** The map, rooms,
story and rules are the author's, but the stock pictures are new
drawings, so a room can look quite unlike the one remembered. The
original file, for anyone who has it, still plays with its own pictures
(section 2).

### 5.1 `acs remake`

```
acs remake FILE MAP.toml --kit kits/fantasy -o OUT.advx
```

`FILE` is any original adventure `acs dump` reads (a C64 disk, a PC
file, an Amiga `adventure` or `.adf`); a bundle is refused, being
Extended already. `MAP.toml` says what in it is stock and what replaces
it. It is made from local copies and stays outside the repository,
beside the corpus, like the rest of the pairing. The kit is a kit
folder (content.md 4.1). The tool reads the adventure, applies the map,
checks everything, and writes the bundle only when no problem is left;
otherwise it lists every problem and writes nothing.

**`MAP.toml`:**

```toml
license = "CC BY-SA 4.0"                # required: the author's licence
name = "COCO'S ADVENTURES"              # optional: the bundle's name (default the adventure's)
byline = "RoePipi"                      # optional (default the adventure's byline)
credits = ["Story, map, rooms, text and own pictures: RoePipi"]
own = [0, 1, 2, 40]                     # the author's own pictures, kept as they are
drop = [90, 91]                         # stock pictures nothing shows: blanked
hd = true                               # optional: false gives stock pictures no HD art (below)

[stock]                                 # stock picture number = kit picture key
3 = "wall_castlestone"
17 = "skeleton"
18 = ""                                 # stock, and the kit has nothing for it yet

[[thing]]
number = 12                             # the adventure's thing number
kit = "longsword"                       # the kit thing whose name and ratings it takes
name = "RUSTY SWORD"                    # optional: a name of its own, over the kit's
keep_ratings = false                    # optional: true takes the name only

[[creature]]
named = "SKELETON"                      # every creature of this name
kit = "skeleton"
name = "BONE GUARD"                     # optional, as for things
keep_ratings = false
```

Picture numbers are the model's (`acs dump`, from 0). Unknown fields are
problems, as in a source folder (content.md 3.1).

- **Every picture is accounted for.** Each picture is in exactly one of
  `own`, `drop` and `[stock]`, or the remake stops. A picture of one colour
  throughout (`Picture::is_blank`, an empty slot) may be in neither: it
  holds no drawing. [choice] The map can't leave a picture out by
  accident, so nothing stock goes through unlisted.
- **A stock picture** takes its kit picture: the kit's tile is the
  picture's Native HD art in the bundle, and its Classic pixels are
  written from the tile as `acs build` writes them (16 x 16, one pixel
  wide, snapped to the adventure's palette; content.md 3.3). A stock
  picture whose key is empty, or names no kit picture, is a problem
  naming it: the list of empty ones is the kit's gap for this adventure.
- **A dropped picture** is stock that nothing in the adventure shows:
  an original keeps every picture of the builder set it started from,
  used or not. It is blanked (every pixel colour 0) and gets no HD art,
  so it needs no kit picture. Something that shows it is a problem
  naming what: a thing the adventure defines (by its picture), a
  terrain, a room's wall (rooms not deleted), an in-use creature
  anywhere (5.1's `[[creature]]` list), or `player_pictures`. A Classic
  new character picks from the master list's in-use creatures'
  pictures (rules/characters.md 2.4), so that covers players too.
- **The author's pictures** keep their pixels and get no HD art, so they
  are drawn Smoothed (content.md 2).
- **`hd = false`** gives the stock pictures their kit picture's Classic
  pixels only, with no HD art, so the bundle has none and every picture
  is drawn the same way, in Original (the default for a bundle without
  art) or Smoothed (client.md 5). For an adventure whose
  pictures are mostly the author's: with HD art, the kit's few tiles stand
  out, sharp, among the author's smoothed ones (the *Coco's Adventures*
  doors in their walls). Default `true`. [choice]
- **A `[[thing]]`** names a thing the adventure defines (not an empty
  slot). It takes the kit thing's name, then `name` if given, and,
  unless `keep_ratings`, its ratings: weight and value for anything
  carried, and for weapons and armour power, range, break chance, attack
  adjustment, "usable by anyone" and "magic". Taking ratings needs the
  kit thing to be the same type, or it is a problem. The rest is the
  author's and stays: the type, the picture number (its pixels are the
  picture's business), the spell, the messages, the "disappears" flags,
  how many ACS may add. Its property bytes are written again from the
  new ratings, with the flags the model doesn't hold kept.
- **A `[[creature]]`** applies to every creature whose name is `named`
  exactly: the master list, every region's residents and random
  creatures, the world map's random creatures, and players and retired
  players saved in the file. A resident is a copy of a master, not a
  link to it, so naming by the stock name is what reaches them all.
  [choice] A `named` that matches nothing is a problem. A creature takes
  the kit creature's name (then `name`) and, unless `keep_ratings`, its
  ratings: constitution, life force, strength, dexterity, speed, wisdom,
  power, size, dodge, parry, armour skill, melee, missile and magic
  defence. Its picture number, class, alignment and strategy, mimicry,
  wealth, readied weapon and armour, what it carries and where it is
  stay the author's, so the adventure's placement and treasure hold.
  A `kit` key is needed unless `name` is given and `keep_ratings` is
  true (a new name only).
- **Everything else stays**: the map, regions, rooms, text, messages,
  theme, palette and every thing and creature the map doesn't name. The
  tool can't tell a stock name from the author's; the map has to.
- **Classic to Extended.** The model's `profile` becomes `extended`; its
  `limits` stay Classic's, which are inside Extended's, so the remake
  plays under the same caps as the original. [choice]
- **The manifest** takes `name` and `byline` (or the adventure's),
  `license`, and `credits`: the map's, then the kit's that aren't
  already listed (content.md 2, 4.1).

**The checks**, before anything is written: every problem above; then
that no picture in the remake has the size and pixels of any picture
the map marks stock or drops (so a stock picture copied to a second
number, or listed as `own`, stops it too; blank pictures aside); then the bundle is
written and read back through the reader's checks (content.md 2). The
playthrough of step 5 is separate: `acs play` on the bundle with a
walkthrough, or by hand.

## 6. Sharing yours

If you made an ACS adventure, or know who did, open an issue or get in
touch. Tell us what it is, which computer it was made on, and as much as
you remember about which pictures you drew yourself. Please don't
attach the disk to a public issue: we'll arrange a private copy, and
nothing is published until the steps above are done.

## 7. Open questions

- **Stock picture hashes.** An HD pack for the builder sets lists a hash
  of each stock picture. A hash names a picture without containing it
  (design.md, "Render modes"), but so far no hash of an EA picture has
  been committed (client.md 10). Whether a builder-set HD pack can be
  published, or ships only as art for players to pair with a local list,
  is the maintainer's call.
- **Builder-set lists.** How close a remake's names and ratings may stay
  to a stock thing's (a "dagger" with ordinary dagger ratings) before it
  counts as copied.
