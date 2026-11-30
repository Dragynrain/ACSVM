# Art: fantasy kit style sheet

Style rules for the fantasy kit (design.md, kits; content.md 4), the
stand-in for the original's fantasy builder set: the same kind of library
(terrain, rooms, things and creatures for a sword-and-sorcery adventure),
with subjects, names and art of our own. Nothing here follows a builder
set's pictures, names, order or statistics, and nothing is checked
against one (fantasy-creatures.md 1). Licensed CC BY 4.0; the kit's art
is CC BY-SA 4.0, like the pirate kit's.

The kit is a sibling of the pirate kit: the same build (framing, outline,
cel shading, 64 px tiles, the same pipeline and scripts) with a palette of
its own. A fantasy adventure and a pirate one should look like two books
from one shelf.

## 1. Direction

**Bright storybook high fantasy.** Castles with blue roofs, green
forests, gold and crimson heraldry, arcane blue and violet. Neutral and
fairly cheerful at base, for the reason the pirate sheet gives
([pirates-style.md](pirates-style.md) 1): bright art can be darkened by a
mood ramp, dark art can't be brightened. A haunted crypt is a mood and a
light, not a second art set.

## 2. Setting

- **Era:** a generic storybook middle ages: castles, walled towns,
  thatched villages, plate and mail, swords, bows and crossbows. No
  gunpowder, no modern objects. Coins are plain gold.
- **Magic** is the one colour family the rest of the world doesn't use:
  arcane blue and violet glows (crystals, runes, wands, orbs), so a
  magic item reads as magic at a glance.
- **The dead and the damned** (skeletons, ghosts, zombies, demons) take
  cool, desaturated colours and glowing eyes on the emissive layer, as
  the pirate kit's supernatural does.
- **Peoples** (elves, dwarves, halflings, merfolk, centaurs) are people
  with their own aims, written like the island peoples of the pirate
  kit: never scenery, never caricature.
- **Casts are mixed** in gender, age, build and skin tone; every person
  row in [fantasy-creatures.md](fantasy-creatures.md) states them.
- **Ours, not a copy.** Never name a fantasy game, film, book or their
  characters in a prompt, and never describe a subject from a builder
  set's picture.

## 3. Characters and rendering

As [pirates-style.md](pirates-style.md) 3 and 4: adult proportions about
six heads tall, front-facing full body with the feet on the baseline,
faces always drawn with clear simple features, the held item naming the
role; cel-painted in 2 or 3 tone steps, light from the top left, cool
shadows and warm highlights, a dark warm outline about 1 px at 64 px, no
baked shadow. The face and hand rules of pirates-style.md 9 apply
unchanged (skin on the skin ramp only, eyes two `outline0` pixels with
skin between, no red at the chin).

Small folk (halflings, pixies) are drawn smaller on the same baseline;
giants and monsters (ogre, cyclops, minotaur, dragon) fill the tile.

## 4. Framing

As [pirates-style.md](pirates-style.md) 6: terrain fills the tile edge to
edge seen from above; objects in a front view tilted slightly from above;
weapons diagonal, point or head up and to the right; creatures as
characters. Doors are overlays, as in the pirate kit (pirates-style.md 11,
Rooms): each door cut free of the wall it was drawn in and laid over every
wall picture, one square per door and wall (section 8, Door overlays).

## 5. Palette

71 colours in 17 hue-shifted ramps, light to dark
([fantasy-palette.json](fantasy-palette.json)). Mid-tones saturated,
darks muted and cooler, lights warmer. The skin ramp is the pirate kit's,
step for step, so a person drawn for one kit sits in the other; the rest
are this kit's own.

| Ramp | Steps | Use |
| --- | --- | --- |
| Outline | 2 | Dark warm brown; near-black for black cloth and openings |
| Skin | 5 | Skin tones, pale to deep (the pirate kit's ramp) |
| Stone | 8 | Castle stone, steel, bone, snow; cool in the darks |
| Forest | 6 | Spring green to dark pine |
| Earth | 3 | Olive: swamp, moss, drab cloth, goblin and troll hides |
| Wood | 4 | Pale oak to dark timber |
| Leather | 3 | Red-brown leather, book covers, fur |
| Crimson | 6 | Heraldic red, cloaks, dragons, demons, blood-red gems |
| Sage | 4 | Grey-green: goblin and orc hides, hooded cloaks, swamp water |
| Blue | 6 | Sky-blue to deep royal blue: water, roofs, robes, arcane glow |
| Violet | 4 | Arcane violet, kept blue-leaning (see below) |
| Gold | 4 | Gold, brass, crowns, coins, sunlight |
| Parchment | 3 | Parchment, sand, linen, light hair |
| Rock | 4 | Brown-grey: cave rock, mountains, worn floors |
| Sand | 3 | Desert dunes, between parchment and wood |
| Ember | 3 | Flame and lava orange |
| Teal | 3 | Ghosts, merfolk, potions, ice highlights |

The first draft had 59 colours in 14 ramps. Ramps were added where
`_scripts/palgaps.py` (research folder) found the most pixels far from
every colour, as the pirate palette was grown: a saturated crimson step
and a sixth dark one (the dragon and the red potion snapped to a dull
salmon), sage (goblin hide and the ranger's cloak fell between olive and
grey), rock (cave walls and passages turned grey-teal) and sand (the
desert broke into ember and parchment streaks). The outline ramp is the
pirate kit's: the LoRA's outlines are a redder near-black than the first
draft's. Creatures and things were snapped before rock and sand existed;
the palette only grew, so their colours are all still on it.

**Violet against the magenta background.** Generation is on flat
`#FF00FF` and the cutter drops magenta pockets (red about equal to blue).
`sprite64.py` treats a pixel as a pocket only when its red is over 150
and at least 0.9 of its blue, and its green under 0.55 of both. Every
violet step fails that test (the light steps carry too much green, the
mid and dark steps too little red), so arcane robes and glows survive the
cut. Keep subjects off pink and red-purple, as the pirate sheet says.

## 6. Generation

The pirate pipeline, unchanged: Z-Image Turbo (FP8 mix), 8 steps, CFG 1,
1024 px, on flat magenta; `sprite64.py`, `palsnap.py` with this palette,
`tidy.py`, the face pass, `terrain64.py` for terrain and rooms, then
`kitcheck.py`, `pack.py` and `kitfolder.py` (pirates-style.md 9, 11, 18).
Scripts and raw art live in `ACSVM-research/art/fantasy` (`_scripts/gen.ps1`
reads a JSON list of subjects, so the subject lines are data).

**Prompt:** `<trigger> <subject line> <framing line> Medieval fantasy. On a
plain flat magenta background.` The subject line follows pirates-style.md
7: role first, then gender, age, build, skin, hair, clothes top to bottom
and the held item. Terrain and room lines carry their own framing, as in
pirates-style.md 11.

**Bootstrap (November 2026).** Round one uses the pirate LoRA v5-s2200
(`acspirates style.`) for figures and things, and v3-final for terrain
and rooms, as the pirate kit's terrain was made. A test of six subjects
(knight, wizard, goblin, dragon, potion, longsword) showed v5 draws
fantasy subjects in the kit's pixel style with no pirate dress when the
subject line says nothing of the sea: the pirate habits (tricorns,
bandanas) come from the word "pirate", not the LoRA.

## 7. Asset list

The kit mirrors what a fantasy adventure of the original's kind needs,
sized to Classic's limits per group (design.md: 16 terrain tiles, up to
46 creature tiles), plus things and rooms in the pirate kit's proportions.

| Group | Pictures | Contents |
| --- | --- | --- |
| Terrain | 16 | Repeating: grassland, forest, dark forest, hills, mountains, snow, swamp, desert, lake. Places: castle, walled town, village, cave mouth, wizard's tower, ruins, temple |
| Floor | 1 | Worn flagstones and packed earth, neutral for every room |
| Walls | 8 | Castle stone, cave rock, dungeon brick, half-timber, log cabin, marble, ice, hedge |
| Floor spaces | 9 | Grass, dirt, cobbles, rug, shallow water, ice, bone-strewn flags, lava pool, pit |
| Doors | 9 | Wooden door, iron door, portcullis, cave passage, double door, rune door, archway, each one square with the wall it was drawn in; stairs down and trapdoor (floor squares) |
| Door overlays | 63 | The seven doors alone (transparent around them), and each on all eight walls |
| Store | 1 | A market stall under a striped awning |
| Set dressing | 22 | Table, throne, bookshelf, altar, statue, fountain, well, barrels, crates, bed, fireplace, anvil, cauldron, brazier, pillar, tree, boulder, gravestone, coffin, banner, bones, cage |
| Documents | 5 | Scroll, spellbook, book, map, sealed letter |
| Weapons | 18 | Dagger, short sword, longsword, greatsword, hand axe, battle axe, mace, war hammer, flail, spear, halberd, quarterstaff; short bow, longbow, crossbow, sling, throwing axes, quiver of arrows |
| Armour | 7 | Leather, chain mail, plate, round shield, kite shield, helmet, wizard's robe |
| Magic and tools | 16 | Three potions (red, blue, green), wand, staff, ring, amulet, orb, rune stone, horn, oil lamp, torch, lantern, iron key, gold key, rope |
| Provisions | 2 | Bread and cheese, healing herbs |
| Treasures | 9 | Gold coins, open chest, gems, crown, chalice, necklace, dragon statuette, silver bars, dragon egg |
| Creatures | 46 | [fantasy-creatures.md](fantasy-creatures.md) |
| Recolour variants | 6 | Red knight, blue-tabard watchman, cursed skeleton, white wolf, green dragon, blue jelly (section 10) |
| **Total** | **238** | All made (November 2026) |

## 8. First round (29 November 2026)

All 169 pictures were made in one night (`ACSVM-research/art/fantasy`):
figures and things with the pirate LoRA v5-s2200 (three seeds for
creatures, two for things), terrain and rooms with v3-final (two seeds),
picked by eye, then `_scripts/process.py` (cut, snap, tidy),
`_scripts/faces.py` with `work/_faces.json` (the hand edits as data),
`_scripts/terrainpick.py` (terrain and room crops), `_scripts/assemble.py`,
`pack.py` and `kitfolder.py`. `kitcheck.py` found nothing to fix; the
closest silhouettes are robed figures (priest and ruler 0.85), told
apart by colour, as in the pirate kit.

**Right first time:** nearly every thing and piece of set dressing, and
37 of the 46 creatures. No pirate dress crept in: the LoRA carries the
style, and in the pirate kit it was the word "pirate" that brought the
tricorns.

**Re-rolls**, with the subject line rewritten:

- **Centaur:** three seeds drew a man riding a horse. "One single
  creature ... where the horse's neck and head should be, the bare torso
  ... grow straight up out of the horse's chest. No horse head, no
  saddle, nobody riding" fixed it on one seed of three.
- **Griffin:** an eagle perched on a lion, then a winged lion. Only
  leading with the head ("Its head is an eagle's head: ... no mane")
  gave an eagle-headed beast, on one seed of four.
- **Beastman:** "hyena-headed" and "gnoll" both drew a bear; a
  wolf-headed beastman reads.
- **Unicorn:** a cartoon pony until "realistic proportions and a small
  head".
- **Mace, flail, sling, statuette:** the mace came out as a hammer until
  "a round iron ball ringed with seven flat flanges ... no hammer face";
  the flail had no chain until the prompt counted its links; the sling
  read as a sceptre until it hung loose from its cords; the statuette
  was a dog until it became "a gold dragon with folded bat wings".
- **Pink and magenta:** the ring's pink ruby and a pink-tinted potion
  were made again as deep red and deep blue, since the cutter takes
  magenta pockets as background (section 5).
- **Lake and swamp:** "calm" water came out as a plain gradient, which
  quilting turned into bands. Asking for ripple rings all over helped,
  but the lake still bands a little. The swamp needed "packed all over".

**Faces (first pass).** As the pirate sheet warns, the people lost their
features in the shrink. 19 of them had eyes, mouths and skin placed by
coordinate (`_scripts/grid.py` prints a head as ramp codes). Faces came
out in four wrong ramps: ember (ranger, monk, bandit), wood (priest,
thief, merchant), leather (druid) and gold (the elf). All were remapped
to the skin ramp, and so were bare arms and hands painted in ember
(`_scripts/skinaudit.py`). Where the brief asked for darker skin than
the model drew (warrior, sorceress, druid, ruler, knight), the skin ramp
was shifted. As in the pirate kit, the priest's East Asian features did
not come through; at 64 px her skin and hair carry who she is.

**The GPU was shared.** For parts of the night other programs held 5 to
10 GB of the 16 GB card. Generation fell from 7 s an image to 40 s
(freeing the text encoder before each image) and then to 3 minutes
(models reloading from a busy disk). `gen.ps1 -NoFreeFirst` keeps the
models loaded when the card is free. Two generation scripts at once
always ran out of memory, so `_scripts/queue.ps1` runs them in turn.

**Door overlays (29 November 2026).** As pirates-style.md 11 (Rooms):
`_scripts/doorcut.ps1` has Qwen-Image-Edit 2511 (Lightning, 4 steps,
seeds 761 and 762) replace each door's wall with flat magenta and keep
the door and its frame; `_scripts/doors.py` cuts it out, shrinks it with
its pick's crop (0.8, k-centroid), snaps it to the palette and lays it
over the eight walls as `rooms/doors/<door>-<wall>.png`, with the door
alone as `rooms/doors/<door>.png` (run it after `terrainpick.py`, before
`assemble.py`). The plain door things (`wooden_door`) take the door
alone; `wooden_door_castlestone` and the rest take a door on a wall. All
seven doors kept their shape on both seeds; notes:

- **Gatehouses:** the portcullis and archway were drawn as whole
  gatehouses with battlements, so their prompt names the battlements,
  towers and stone blocks to remove; only the arch and the opening are
  left. They stand a little smaller than the other doors, as in their
  picks.
- **The portcullis lost its bars:** the edit redrew them dark brown on
  black, which the shrink merges into one dark opening. `doors.py`
  paints the grille back (an iron-grey bar every third column and three
  crossbars on the opening's near-black), a hand edit as data like
  `faces.py`'s.
- **Cave passage:** seed 761 left a faint square in the background, so
  the kit takes seed 762.

`pack.py` now takes a pick by the whole tile key (`doorcut/picks.json`
maps `rooms/doors/woodendoor` to its edit) before one by stem, so the
door alone traces to its edit and back to the first generation while
`rooms/woodendoor` keeps its own pick. A door on a wall is recorded as a
composite of the two.

**Faces and held items, second pass (29 November 2026).** Every creature
and person checked at 1x, 3x and 10 to 12x, with pirates-style.md 9's
rules; 36 tiles changed. The edits are research `work/_faces2.json`,
applied after the first pass's (`faces.py` now takes several edit files
in order, and short ramp codes such as `k2` as well as `skin2`;
`grid.py` learned the rock and sand ramps).

- **Monsters with no face at 1x:** the zombie's sockets made even (two
  2x2 blocks); the troll got two eyes beside its long nose; the ogre's
  blotches became two eyes, a brow and a nose in its own wood ramp. The
  ghost's and mummy's eyes are dark for now (one dark teal pixel each
  for the ghost, two-pixel `outline0` sockets for the mummy): white eyes on a pale face vanish at 1x,
  so the glow is left to the emissive layer.
- **Lost in the shrink:** the merfolk, the treefolk (a lit brow ridge
  over each eye and a smile, since dark eyes on dark bark had no value
  step) and the centaur, whose head was a brown blur: the man's half is
  on the skin ramp now, with a face painted by coordinate. The skeleton's
  sockets are two 2x2 blocks; the pixie has eyes, skin-ramp face and
  orange hair in place of red.
- **Animals' eyes,** each with a value step against its fur or hide: a
  yellow eye under a dark brow (wolf, beastman), two dark eyes above the
  muzzle (bear), yellow with a dark pupil (lizardfolk, dragon), yellow on
  red (demon), and a lighter ring round the rat's; the minotaur has eyes
  and a pale muzzle with nostrils, the griffin and the unicorn an eye
  each.
- **People:** dark faces (warrior, sorceress, druid, ruler) have
  `outline1` eyes with a skin-2 bridge between them and on the lit
  cheek, as pirates-style.md 9 says for a k3 face. The druid's mask was
  the straight edge between face and beard: the cheeks now run down into
  the beard, which has a mouth and shading on the right. The barbarian's
  and the bandit's red hair is auburn (leather ramp); the guard's face is
  6 wide with eyes two apart and a chin beard; the dwarf's brim row is a
  skin shadow; the wizard's mouth sits centred in his beard.
- **Hands and held items:** the guard's and the bandit's hands were in
  sand, wood and ember, now skin. The thief had no dagger at all (one
  hangs from the fist now, gold guard, light left edge); the bandit's
  sword, one pixel wide and read as a cane, is two wide with a crossguard
  and pommel; the guard's spearhead has a light upper edge; the priest's
  mace is a flanged head with a gold collar; the orc's cleaver, a grey
  lump, is a blade with a light spine, a dark edge, a hole near the
  spine and its handle at the corner (with the handle centred it read as
  a toolbox).

**Still to do:** hero idle loops (pirates-style.md 19), if a fantasy
adventure wants them.

## 9. Kit LoRA

**v1 (29 November 2026), trigger `acsfantasy style.`** Trained like the
pirate v4 and v5 (pirates-style.md 10): the finished 64 px tiles scaled
16x onto flat magenta, captioned with the subject line and the framing
line, where the tile differs from the prompt the caption says what is
there (the ogre holds a hammer, the guard a spear). 126 tiles: the 46
creatures and 80 things, less five whose tile did not match its caption
at the time. Same settings as pirate v5, 40 epochs, 5,040 steps, about
an hour. Installed as `acsfantasy/acsfantasy-v1` (and `-s3780`, epoch 30).

Test against pirate v5-s2200 on six subjects outside the set (paladin,
bard, harpy, goblet, ballista, toadstools; seed 801 and 802):

- **Closer to finished pixel art:** on the 12 test tiles `tidy.py` fixed
  78 stray pixels against 154 for v5, with the same outline work; the
  background is a flatter magenta.
- **Same subjects, same misses:** both drew the harpy as a plain eagle,
  and v1's ballista is worse than v5's. Hybrids need a subject line that
  leads with the odd part, as the griffin did (section 8).

Use v1 for new fantasy kit pictures; keep v5 to hand for objects it
draws badly.

**v2 (29 November 2026), the same trigger.** v1's set and settings on the
126 tiles after the second face pass (section 8; research
`_scripts/dataset2.py`, captions changed where that pass changed the
tile: auburn hair, the bandit's sword, the ghost's and mummy's dark
eyes). 40 epochs, 5,040 steps, 62 minutes; installed as
`acsfantasy/acsfantasy-v2` (and `-s3780`). On v1's test (same six
subjects and seeds; research `_scripts/loratest2.ps1`, then
`_scripts/loracheck.py` for cut, snap and tidy) it is no step forward:

- **Strays:** `tidy.py` fixed 121 on the 12 tiles against v1's 78
  (`loracheck.py` gives 78 for v1 too, so the counts compare).
- **Faces:** the paladin's and bard's heads come out much as v1's, a
  skin patch with no readable eyes at 64 px. Some 40 hand-finished faces
  in 126 tiles do not teach the model 1 px features; they are still
  placed by hand.
- **Subjects:** the same, both draw the harpy as an eagle; the goblet,
  toadstools and ballista differ only in detail.

Keep v1 for new pictures. v2 stays installed for comparison.

## 10. Layers, animation and variants (29 November 2026)

As the pirate kit's (pirates-style.md 13 to 17), with the same scripts;
like those, art made ahead of the client, which reads none of it yet.
The scripts named the pirate palette's ramps by first letter, which
collides here (stone, sage and sand); a palette may now give its own
letters as `_codes`, and the fantasy palette does (grid.py's: `s` stone,
`g` sage, `d` sand, `r` rock and so on).

- **Moods** ([fantasy-moods.json](fantasy-moods.json), `scripts/mood.py`):
  the pirate kit's four (night, fog, cursed, underwater) with the same
  parameters on this palette, so a client has one set of mood names.
- **Emissive** ([fantasy-emissive.json](fantasy-emissive.json)): 26
  tiles. Flames (torch, lantern, brazier, fireplace, the fire under the
  cauldron, the dragon's breath), the lava pool, magic (the orb, the
  wand's and the staff's tips, the rune stone, the sorceress's orb) and
  the rune door's runes in all nine of its pictures; and eyes: the
  ghost's dark pixels glow white and the mummy's sockets yellow (the
  second face pass left them dark for this), the demon's yellow, the
  vampire's red at 0.6, the dragon's with its fire. The oil lamp was
  left out: it has no flame, and its first entry lit the handle.
- **Normal maps:** every tile, `scripts/normals.py`, unchanged.
- **Animation** ([fantasy-anim.json](fantasy-anim.json)): water waves on
  the lake and the shallow-water floor; colour cycles on the lava pool
  and the five fires (the brazier and the cauldron's fire flicker in two
  frames: a third came out the same as the first); a 1 px bob for the
  ghost, the pixie and the floating eye.
- **Variants** ([fantasy-variants.json](fantasy-variants.json), research
  `work/variants`, which `assemble.py` copies into `final/variants`):

| Variant | From | Swap |
| --- | --- | --- |
| Red knight | Knight | Blue to crimson: a rival lord's knight |
| Watchman | Guard | Gold tabard to blue: a second town's watch |
| Cursed skeleton | Skeleton | The cursed mood |
| White wolf | Wolf | Stone squeezed into its four lightest steps |
| Green dragon | Dragon | Crimson to forest; the red edge of its flame goes green too, a poison breath |
| Blue jelly | Ooze | Forest to blue |

Each is a creature of its own in `scripts/kitcreatures_fantasy.py`
(ratings near its base's; the cursed skeleton and the jelly keep
`non_magic_half`), so the kit has 238 pictures and 52 creatures.
`pack.py --layer emit=work/final-emit --layer normal=work/final-normals`
packs the layers beside the atlas in research `pack/`; the kit folder
carries only the base atlas, as the pirate kit's does.

**Checks again** (`kitcheck.py`, research `check2/`, 175 tiles: the
creatures, things, variants, terrain and rooms; door overlays are the
doors already checked): nothing to fix. The second face pass moved no
silhouette, so the old pairs stand (priest and ruler 0.85, knight and
skeleton 0.83). The new flags are the three variants of standing
figures against their bases (IoU 1.0), told apart by colour by design.
In the colour-blind views every variant still parts from its base by
blue against yellow or by lightness; the closest is the green dragon,
which under deuteranopia turns the red dragon's olive but stays a step
lighter (mean lightness 0.54 against 0.44), and under protanopia, which
darkens red, they part clearly.
