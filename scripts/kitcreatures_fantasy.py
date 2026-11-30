"""The fantasy kit's creature table, for scripts/kitcreatures.py fantasy.

One row per picture in docs/art/fantasy-creatures.md, in its order. Names and
ratings are this kit's own, set by role and band, never from a builder set.
Columns as in kitcreatures.py: key, name, picture, (con, str, dex, spd, wis,
size), (dodge, parry, melee, missile, armor_skill), alignment, flags, wealth,
weapon, armor, extra carries.
"""

FANTASY = [
    # People: the bands run townsfolk (merchant, ruler), adventurers, then champions.
    ("knight", "KNIGHT", "knight", (20, 16, 12, 5, 12, 12), (18, 36, 48, 10, 40), "neutral", "brave", 150, "longsword", "plate_armour", ["kite_shield"]),
    ("warrior", "WARRIOR", "warrior", (16, 14, 14, 6, 10, 11), (24, 30, 40, 16, 25), "neutral", "brave", 40, "spear", "chain_mail", ["round_shield"]),
    ("barbarian", "BARBARIAN", "barbarian", (22, 19, 12, 6, 8, 13), (20, 20, 46, 8, 5), "enemy", "aggressive brave", 30, "battle_axe", "leather_armour", []),
    ("ranger", "RANGER", "ranger", (14, 12, 16, 7, 13, 10), (30, 20, 30, 44, 10), "neutral", "", 40, "longbow", "leather_armour", ["dagger", "arrows"]),
    ("wizard", "WIZARD", "wizard", (10, 6, 11, 5, 24, 9), (18, 10, 12, 10, 0), "neutral", "", 200, "quarterstaff", "robe", ["fire_bolt", "ward"]),
    ("sorceress", "SORCERER", "sorceress", (12, 7, 12, 5, 24, 10), (20, 12, 14, 10, 0), "enemy", "aggressive", 250, "dagger", "robe", ["fire_bolt", "wither"]),
    ("priest", "PRIEST", "priest", (14, 11, 10, 5, 20, 10), (16, 24, 30, 6, 20), "friend", "brave", 80, "mace", "chain_mail", ["mend", "healing_herbs"]),
    ("druid", "DRUID", "druid", (13, 10, 12, 5, 20, 10), (22, 18, 24, 12, 0), "neutral", "", 20, "quarterstaff", None, ["mend"]),
    ("thief", "THIEF", "thief", (10, 8, 17, 8, 12, 8), (34, 14, 22, 20, 0), "thief", "", 40, "dagger", "leather_armour", []),
    ("bandit", "BANDIT", "bandit", (13, 12, 13, 6, 9, 10), (22, 18, 30, 16, 10), "enemy", "aggressive", 30, "short_sword", "leather_armour", []),
    ("guard", "GUARD", "guard", (15, 13, 11, 5, 9, 11), (16, 24, 34, 12, 25), "neutral", "brave", 15, "halberd", "chain_mail", ["helmet"]),
    ("ruler", "RULER", "ruler", (12, 9, 10, 4, 18, 10), (14, 16, 20, 8, 0), "friend", "", 1000, "dagger", None, ["crown"]),
    ("merchant", "MERCHANT", "merchant", (11, 9, 9, 4, 14, 11), (12, 10, 16, 8, 0), "friend", "", 300, "dagger", None, []),
    ("monk", "MONK", "monk", (15, 12, 18, 8, 16, 10), (36, 30, 38, 10, 0), "neutral", "", 0, "quarterstaff", None, []),
    ("dwarf", "DWARF", "dwarf", (19, 15, 10, 4, 12, 8), (16, 32, 42, 10, 35), "neutral", "brave", 120, "war_hammer", "chain_mail", ["helmet"]),
    ("elf", "ELF", "elf", (13, 11, 18, 8, 17, 10), (34, 26, 36, 40, 10), "neutral", "", 80, "short_sword", "leather_armour", ["longbow", "arrows"]),
    # Small folk and fey
    ("halfling", "HALFLING", "halfling", (10, 7, 16, 6, 13, 5), (34, 12, 18, 28, 0), "friend", "", 30, "dagger", None, ["sling", "bread"]),
    ("pixie", "PIXIE", "pixie", (4, 2, 20, 12, 18, 1), (50, 0, 10, 0, 0), "thief", "", 0, "sting", None, []),
    ("dryad", "DRYAD", "dryad", (14, 8, 14, 6, 20, 10), (28, 10, 20, 0, 0), "neutral", "", 0, "claws", None, ["mend"]),
    ("treefolk", "TREEFOLK", "treefolk", (36, 24, 6, 2, 16, 24), (4, 20, 44, 0, 40), "neutral", "brave", 0, "slam", None, []),
    ("merfolk", "MERFOLK", "merfolk", (14, 11, 15, 6, 15, 10), (26, 22, 34, 20, 0), "neutral", "", 40, "spear", None, []),
    ("centaur", "CENTAUR", "centaur", (20, 17, 14, 10, 13, 16), (24, 20, 38, 42, 10), "neutral", "brave", 20, "shortbow", None, ["arrows", "spear"]),
    # Foes
    ("goblin", "GOBLIN", "goblin", (8, 7, 15, 7, 7, 6), (28, 10, 20, 14, 5), "enemy", "aggressive", 8, "dagger", None, []),
    ("orc", "ORC", "orc", (15, 15, 11, 5, 7, 12), (16, 22, 38, 12, 15), "enemy", "aggressive brave", 12, "battle_axe", "leather_armour", []),
    ("ogre", "OGRE", "ogre", (30, 24, 6, 4, 5, 22), (6, 14, 46, 0, 20), "enemy", "aggressive brave", 40, "slam", None, []),
    ("troll", "TROLL", "troll", (32, 22, 10, 5, 5, 20), (12, 10, 48, 0, 30), "enemy", "aggressive brave", 20, "claws", None, []),
    ("lizardfolk", "LIZARD FOLK", "lizardfolk", (16, 14, 13, 6, 8, 12), (20, 18, 36, 14, 20), "enemy", "aggressive", 10, "spear", None, []),
    ("beastman", "BEASTMAN", "beastman", (17, 15, 13, 7, 6, 13), (20, 16, 40, 0, 15), "enemy", "aggressive brave", 15, "flail", "chain_mail", []),
    ("cyclops", "CYCLOPS", "cyclops", (38, 26, 7, 4, 6, 26), (6, 10, 50, 20, 20), "enemy", "aggressive brave", 60, "slam", None, []),
    ("minotaur", "MINOTAUR", "minotaur", (34, 25, 11, 7, 7, 22), (14, 24, 54, 0, 25), "enemy", "aggressive brave", 80, "battle_axe", None, []),
    # The dead and the damned
    ("skeleton", "SKELETON", "skeleton", (12, 12, 10, 5, 4, 10), (12, 18, 30, 0, 10), "enemy", "aggressive brave", 5, "short_sword", None, ["round_shield"]),
    ("zombie", "ZOMBIE", "zombie", (20, 15, 5, 3, 2, 11), (4, 0, 30, 0, 10), "enemy", "aggressive brave", 2, "claws", None, []),
    ("ghost", "GHOST", "ghost", (14, 6, 16, 7, 18, 9), (40, 0, 30, 0, 0), "enemy", "aggressive brave", 0, "grave_touch", None, []),
    ("mummy", "MUMMY", "mummy", (26, 18, 7, 3, 10, 12), (8, 14, 40, 0, 20), "enemy", "aggressive brave", 100, "grave_touch", None, []),
    ("vampire", "VAMPIRE", "vampire", (28, 18, 17, 8, 20, 11), (30, 30, 50, 0, 10), "enemy", "aggressive brave", 400, "fangs", None, ["wither"]),
    ("demon", "DEMON", "demon", (40, 24, 14, 8, 22, 18), (24, 30, 56, 0, 30), "enemy", "aggressive brave", 200, "claws", None, ["fire_bolt"]),
    # Beasts: natural weapons, Size and Strength
    ("wolf", "WOLF", "wolf", (12, 11, 15, 10, 4, 8), (26, 0, 34, 0, 0), "enemy", "aggressive", 0, "teeth", None, []),
    ("bear", "BEAR", "bear", (24, 21, 9, 7, 4, 18), (10, 0, 46, 0, 15), "enemy", "aggressive brave", 0, "claws", None, []),
    ("giant_spider", "GIANT SPIDER", "spider", (10, 10, 16, 8, 3, 8), (28, 0, 32, 0, 5), "enemy", "aggressive", 0, "venom", None, []),
    ("giant_rat", "GIANT RAT", "rat", (6, 5, 15, 8, 2, 4), (30, 0, 20, 0, 0), "enemy", "aggressive", 0, "teeth", None, []),
    ("giant_snake", "GIANT SNAKE", "serpent", (18, 17, 13, 6, 3, 16), (18, 0, 40, 0, 10), "enemy", "aggressive brave", 0, "venom", None, []),
    # Wonders and monsters
    ("dragon", "DRAGON", "dragon", (60, 30, 12, 9, 24, 31), (10, 30, 64, 50, 50), "enemy", "aggressive brave", 3000, "claws", None, ["fire_breath"]),
    ("griffin", "GRIFFIN", "griffin", (24, 20, 16, 12, 8, 18), (28, 0, 48, 0, 15), "neutral", "brave", 0, "claws", None, []),
    ("unicorn", "UNICORN", "unicorn", (22, 16, 17, 12, 22, 16), (32, 20, 40, 0, 10), "friend", "brave", 0, "horn_strike", None, ["mend"]),
    ("floating_eye", "FLOATING EYE", "floating_eye", (16, 4, 8, 3, 24, 10), (10, 0, 10, 36, 0), "enemy", "aggressive", 0, "slam", None, ["eye_ray", "wither"]),
    ("ooze", "OOZE", "ooze", (24, 12, 3, 2, 1, 12), (0, 0, 30, 0, 40), "enemy", "aggressive brave", 10, "acid", None, []),
    # Recolour variants (fantasy-style.md 10, fantasy-variants.json): a picture of their own,
    # ratings near their base's.
    ("red_knight", "RED KNIGHT", "knight_red", (20, 16, 12, 5, 12, 12), (18, 36, 48, 10, 40), "enemy", "aggressive brave", 150, "longsword", "plate_armour", ["kite_shield"]),
    ("watchman", "WATCHMAN", "guard_blue", (15, 13, 11, 5, 9, 11), (16, 24, 34, 12, 25), "neutral", "brave", 15, "halberd", "chain_mail", ["helmet"]),
    ("cursed_skeleton", "CURSED SKELETON", "skeleton_cursed", (14, 14, 10, 5, 5, 10), (14, 20, 34, 0, 12), "enemy", "aggressive brave", 10, "short_sword", None, ["round_shield"]),
    ("white_wolf", "WHITE WOLF", "wolf_white", (14, 12, 15, 10, 5, 9), (28, 0, 36, 0, 0), "enemy", "aggressive", 0, "teeth", None, []),
    ("green_dragon", "GREEN DRAGON", "dragon_green", (50, 28, 13, 9, 22, 28), (12, 28, 60, 46, 45), "enemy", "aggressive brave", 2000, "claws", None, ["fire_breath"]),
    ("blue_jelly", "BLUE JELLY", "ooze_blue", (22, 10, 3, 2, 1, 11), (0, 0, 28, 0, 40), "enemy", "aggressive brave", 10, "acid", None, []),
]

# Magic defence: the dead and the damned; ghosts only magic hurts; the ooze
# shrugs off half of what isn't magic.
FANTASY_DEFENCE = {
    "skeleton": "non_magic_half",
    "zombie": "non_magic_half",
    "mummy": "non_magic_half",
    "vampire": "non_magic_half",
    "demon": "non_magic_half",
    "ghost": "only_magic",
    "ooze": "non_magic_half",
    "cursed_skeleton": "non_magic_half",
    "blue_jelly": "non_magic_half",
}
