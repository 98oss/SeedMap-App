//! Top-down colours for blocks, and biome tints for grass, leaves and water.
//! Colours are averages of the default textures, so a terrain render reads
//! like the world seen from above. Unknown (including modded) blocks fall
//! back to keyword guesses on their name.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Air,
    /// Decoration the eye looks past from above: flowers, torches, rails.
    Plant,
    Water,
    Lava,
    /// Snow layers: drawn white on top of the block below.
    Snow,
    Solid,
    Leaves,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    None,
    Grass,
    Foliage,
    Water,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockInfo {
    pub rgb: [u8; 3],
    pub kind: Kind,
    pub tint: Tint,
}

const fn solid(r: u8, g: u8, b: u8) -> BlockInfo {
    BlockInfo { rgb: [r, g, b], kind: Kind::Solid, tint: Tint::None }
}
const fn plant() -> BlockInfo {
    BlockInfo { rgb: [0, 0, 0], kind: Kind::Plant, tint: Tint::None }
}
pub const AIR: BlockInfo = BlockInfo { rgb: [0, 0, 0], kind: Kind::Air, tint: Tint::None };
const WATER: BlockInfo = BlockInfo { rgb: [255, 255, 255], kind: Kind::Water, tint: Tint::Water };
const LAVA: BlockInfo = BlockInfo { rgb: [207, 92, 20], kind: Kind::Lava, tint: Tint::None };
const SNOW: BlockInfo = BlockInfo { rgb: [249, 254, 254], kind: Kind::Snow, tint: Tint::None };
const FOLIAGE: BlockInfo = BlockInfo { rgb: [255, 255, 255], kind: Kind::Leaves, tint: Tint::Foliage };
const GRASS_BLOCK: BlockInfo = BlockInfo { rgb: [255, 255, 255], kind: Kind::Solid, tint: Tint::Grass };

const DYES: [(&str, [u8; 3]); 16] = [
    ("white", [234, 236, 237]), ("orange", [241, 118, 20]), ("magenta", [189, 68, 179]),
    ("light_blue", [58, 175, 217]), ("yellow", [248, 198, 40]), ("lime", [112, 185, 26]),
    ("pink", [237, 141, 172]), ("gray", [62, 68, 72]), ("light_gray", [142, 142, 135]),
    ("cyan", [21, 137, 145]), ("purple", [121, 42, 173]), ("blue", [53, 57, 157]),
    ("brown", [114, 72, 41]), ("green", [84, 109, 27]), ("red", [161, 39, 35]), ("black", [21, 21, 25]),
];

const TERRACOTTA: [[u8; 3]; 16] = [
    [210, 178, 161], [162, 84, 38], [150, 88, 109], [113, 109, 138], [186, 133, 35], [104, 118, 53],
    [162, 78, 79], [58, 42, 36], [135, 107, 98], [87, 91, 91], [118, 70, 86], [74, 60, 91],
    [77, 51, 36], [76, 83, 42], [143, 61, 47], [37, 23, 16],
];

/// (wood type, planks, log/stem top)
const WOODS: [(&str, [u8; 3], [u8; 3]); 13] = [
    ("oak", [162, 130, 78], [151, 122, 73]),
    ("spruce", [114, 84, 48], [106, 80, 48]),
    ("birch", [192, 175, 121], [193, 179, 135]),
    ("jungle", [160, 115, 80], [149, 109, 70]),
    ("acacia", [168, 90, 50], [150, 88, 55]),
    ("dark_oak", [66, 43, 20], [79, 50, 24]),
    ("mangrove", [117, 54, 48], [102, 48, 42]),
    ("cherry", [226, 178, 172], [185, 141, 137]),
    ("pale_oak", [227, 217, 214], [200, 190, 186]),
    ("bamboo", [193, 173, 80], [139, 141, 62]),
    ("crimson", [101, 48, 70], [92, 25, 29]),
    ("warped", [43, 104, 99], [43, 104, 99]),
    ("azalea", [101, 124, 47], [101, 124, 47]),
];

fn exact(path: &str) -> Option<BlockInfo> {
    Some(match path {
        "air" | "cave_air" | "void_air" | "structure_void" | "barrier" | "light" => AIR,
        "water" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" => WATER,
        "lava" => LAVA,
        "snow" => SNOW,
        "snow_block" | "powder_snow" => solid(249, 254, 254),
        "grass_block" => GRASS_BLOCK,
        "short_grass" | "grass" | "tall_grass" | "fern" | "large_fern" => {
            BlockInfo { rgb: [255, 255, 255], kind: Kind::Plant, tint: Tint::Grass }
        }
        "vine" => BlockInfo { rgb: [255, 255, 255], kind: Kind::Plant, tint: Tint::Foliage },
        "sugar_cane" => BlockInfo { rgb: [190, 230, 160], kind: Kind::Solid, tint: Tint::Grass },
        "lily_pad" => solid(32, 128, 48),
        "dirt" => solid(134, 96, 67),
        "coarse_dirt" => solid(119, 85, 59),
        "rooted_dirt" => solid(144, 103, 76),
        "podzol" => solid(91, 63, 24),
        "mycelium" => solid(111, 99, 105),
        "mud" => solid(60, 57, 60),
        "farmland" => solid(143, 102, 70),
        "dirt_path" | "grass_path" => solid(148, 121, 65),
        "clay" => solid(160, 166, 179),
        "gravel" | "suspicious_gravel" => solid(131, 127, 126),
        "sand" | "suspicious_sand" => solid(219, 207, 163),
        "red_sand" => solid(190, 102, 33),
        "stone" | "infested_stone" => solid(125, 125, 125),
        "cobblestone" => solid(127, 127, 127),
        "mossy_cobblestone" => solid(110, 118, 94),
        "smooth_stone" => solid(158, 158, 158),
        "granite" | "polished_granite" => solid(149, 103, 85),
        "diorite" | "polished_diorite" => solid(188, 188, 188),
        "andesite" | "polished_andesite" => solid(136, 136, 136),
        "deepslate" | "polished_deepslate" | "deepslate_tiles" | "deepslate_bricks" => solid(80, 80, 82),
        "cobbled_deepslate" => solid(77, 77, 80),
        "tuff" | "polished_tuff" | "tuff_bricks" => solid(108, 109, 102),
        "calcite" => solid(223, 224, 220),
        "dripstone_block" | "pointed_dripstone" => solid(134, 107, 92),
        "bedrock" => solid(85, 85, 85),
        "obsidian" => solid(15, 10, 24),
        "crying_obsidian" => solid(32, 10, 60),
        "ice" | "frosted_ice" => solid(145, 183, 253),
        "packed_ice" => solid(141, 180, 250),
        "blue_ice" => solid(116, 167, 253),
        "sandstone" | "smooth_sandstone" | "cut_sandstone" | "chiseled_sandstone" => solid(216, 203, 155),
        "red_sandstone" | "smooth_red_sandstone" | "cut_red_sandstone" | "chiseled_red_sandstone" => solid(186, 99, 29),
        "terracotta" => solid(152, 94, 67),
        "moss_block" | "moss_carpet" => solid(89, 109, 45),
        "pale_moss_block" | "pale_moss_carpet" => solid(106, 112, 104),
        "azalea" => BlockInfo { rgb: [101, 124, 47], kind: Kind::Leaves, tint: Tint::None },
        "flowering_azalea" => BlockInfo { rgb: [112, 121, 64], kind: Kind::Leaves, tint: Tint::None },
        "spruce_leaves" => BlockInfo { rgb: [97, 153, 97], kind: Kind::Leaves, tint: Tint::None },
        "birch_leaves" => BlockInfo { rgb: [128, 167, 85], kind: Kind::Leaves, tint: Tint::None },
        "cherry_leaves" => BlockInfo { rgb: [229, 172, 194], kind: Kind::Leaves, tint: Tint::None },
        "azalea_leaves" => BlockInfo { rgb: [90, 114, 44], kind: Kind::Leaves, tint: Tint::None },
        "flowering_azalea_leaves" => BlockInfo { rgb: [100, 111, 61], kind: Kind::Leaves, tint: Tint::None },
        "pale_oak_leaves" => BlockInfo { rgb: [130, 136, 123], kind: Kind::Leaves, tint: Tint::None },
        "netherrack" => solid(97, 38, 38),
        "nether_wart_block" => solid(114, 2, 2),
        "warped_wart_block" => solid(22, 119, 121),
        "crimson_nylium" => solid(130, 31, 31),
        "warped_nylium" => solid(43, 114, 101),
        "soul_sand" => solid(81, 62, 50),
        "soul_soil" => solid(75, 57, 46),
        "basalt" | "polished_basalt" | "smooth_basalt" => solid(73, 72, 77),
        "blackstone" | "polished_blackstone" | "polished_blackstone_bricks" | "gilded_blackstone" => solid(42, 36, 41),
        "magma_block" => solid(142, 63, 31),
        "glowstone" => solid(171, 131, 84),
        "shroomlight" => solid(240, 146, 70),
        "ancient_debris" => solid(94, 66, 58),
        "nether_gold_ore" | "nether_quartz_ore" => solid(115, 54, 42),
        "end_stone" => solid(219, 222, 158),
        "end_stone_bricks" => solid(218, 224, 162),
        "purpur_block" | "purpur_pillar" => solid(169, 125, 169),
        "chorus_plant" => solid(93, 57, 93),
        "chorus_flower" => solid(151, 120, 151),
        "cactus" => solid(85, 127, 43),
        "pumpkin" | "carved_pumpkin" | "jack_o_lantern" => solid(198, 118, 24),
        "melon" => solid(111, 145, 30),
        "hay_block" => solid(166, 136, 38),
        "bamboo" => solid(94, 145, 34),
        "brown_mushroom_block" => solid(149, 111, 81),
        "red_mushroom_block" => solid(200, 46, 45),
        "mushroom_stem" => solid(203, 196, 185),
        "tube_coral_block" => solid(49, 87, 207),
        "brain_coral_block" => solid(207, 91, 159),
        "bubble_coral_block" => solid(165, 26, 162),
        "fire_coral_block" => solid(163, 35, 46),
        "horn_coral_block" => solid(216, 200, 66),
        "sculk" | "sculk_catalyst" | "sculk_vein" | "sculk_sensor" | "sculk_shrieker" => solid(12, 29, 36),
        "amethyst_block" | "budding_amethyst" => solid(134, 98, 191),
        "glass" | "glass_pane" => solid(175, 213, 219),
        "tinted_glass" => solid(44, 38, 46),
        "bricks" => solid(150, 97, 83),
        "stone_bricks" | "chiseled_stone_bricks" | "cracked_stone_bricks" => solid(122, 121, 122),
        "mossy_stone_bricks" => solid(115, 121, 105),
        "nether_bricks" | "cracked_nether_bricks" | "chiseled_nether_bricks" => solid(44, 21, 26),
        "red_nether_bricks" => solid(69, 7, 9),
        "mud_bricks" | "packed_mud" => solid(137, 103, 79),
        "prismarine" => solid(99, 156, 151),
        "prismarine_bricks" => solid(99, 171, 158),
        "dark_prismarine" => solid(51, 91, 75),
        "sea_lantern" => solid(172, 199, 190),
        "quartz_block" | "smooth_quartz" | "quartz_pillar" | "chiseled_quartz_block" | "quartz_bricks" => solid(235, 229, 222),
        "iron_block" => solid(220, 220, 220),
        "gold_block" => solid(246, 208, 61),
        "diamond_block" => solid(98, 237, 228),
        "emerald_block" => solid(42, 203, 87),
        "lapis_block" => solid(31, 67, 140),
        "redstone_block" => solid(175, 24, 5),
        "coal_block" => solid(16, 16, 16),
        "netherite_block" => solid(66, 61, 63),
        "bookshelf" | "chiseled_bookshelf" => solid(117, 94, 59),
        "crafting_table" => solid(120, 73, 42),
        "furnace" | "blast_furnace" | "smoker" | "dispenser" | "dropper" | "observer" => solid(110, 110, 110),
        "chest" | "trapped_chest" | "barrel" => solid(150, 108, 50),
        "tnt" => solid(219, 68, 26),
        "sponge" | "wet_sponge" => solid(195, 192, 74),
        "slime_block" => solid(111, 192, 91),
        "honey_block" => solid(251, 185, 52),
        "beehive" | "bee_nest" => solid(183, 148, 81),
        "spawner" => solid(36, 46, 62),
        "trial_spawner" | "vault" => solid(60, 72, 80),
        "resin_block" | "resin_bricks" => solid(217, 99, 25),
        "creaking_heart" => solid(99, 80, 70),
        _ => return None,
    })
}

fn dye_index(s: &str) -> Option<usize> {
    // Longest names first so "light_blue_" isn't read as "blue_".
    let mut best: Option<(usize, usize)> = None;
    for (i, (d, _)) in DYES.iter().enumerate() {
        if s.starts_with(d) && s[d.len()..].starts_with('_') && best.map_or(true, |(_, l)| d.len() > l) {
            best = Some((i, d.len()));
        }
    }
    best.map(|(i, _)| i)
}

fn wood(s: &str) -> Option<([u8; 3], [u8; 3])> {
    WOODS
        .iter()
        .filter(|(w, _, _)| s.starts_with(w) && s[w.len()..].starts_with('_'))
        .max_by_key(|(w, _, _)| w.len())
        .map(|&(_, p, l)| (p, l))
}

const SHAPE_SUFFIXES: [&str; 13] = [
    "_wall_hanging_sign", "_hanging_sign", "_wall_sign", "_sign", "_stairs", "_slab", "_wall",
    "_fence_gate", "_fence", "_trapdoor", "_door", "_pressure_plate", "_button",
];

/// Colour and kind of a block, from its namespaced id ("minecraft:oak_log").
pub fn block_info(name: &str) -> BlockInfo {
    let path = name.rsplit(':').next().unwrap_or(name);
    let path = path.strip_prefix("waxed_").unwrap_or(path);
    if let Some(b) = exact(path) {
        return b;
    }
    // Shapes made from another block: "oak_stairs", "stone_brick_slab".
    for suf in SHAPE_SUFFIXES {
        if let Some(base) = path.strip_suffix(suf) {
            if matches!(suf, "_button" | "_pressure_plate" | "_sign" | "_wall_sign" | "_hanging_sign" | "_wall_hanging_sign") {
                return plant();
            }
            if let Some((planks, _)) = wood(&format!("{base}_")) {
                return solid(planks[0], planks[1], planks[2]);
            }
            for cand in [base.to_string(), format!("{base}s"), format!("{base}_block")] {
                if let Some(b) = exact(&cand) {
                    return b;
                }
            }
            return guess(base);
        }
    }
    if path.ends_with("_leaves") {
        return FOLIAGE;
    }
    if let Some((planks, log)) = wood(path) {
        if path.ends_with("_planks") {
            return solid(planks[0], planks[1], planks[2]);
        }
        if ["_log", "_wood", "_stem", "_hyphae", "_block"].iter().any(|s| path.ends_with(s)) {
            return solid(log[0], log[1], log[2]);
        }
    }
    if let Some(i) = dye_index(path) {
        let rest = &path[DYES[i].0.len() + 1..];
        let c = DYES[i].1;
        return match rest {
            "terracotta" | "glazed_terracotta" => {
                let t = TERRACOTTA[i];
                solid(t[0], t[1], t[2])
            }
            "wool" | "carpet" | "concrete" | "concrete_powder" | "shulker_box" | "bed" | "stained_glass"
            | "stained_glass_pane" => solid(c[0], c[1], c[2]),
            _ => plant(), // candles, banners
        };
    }
    if path.contains("copper") {
        return if path.contains("oxidized") {
            solid(82, 162, 132)
        } else if path.contains("weathered") {
            solid(108, 153, 110)
        } else if path.contains("exposed") {
            solid(161, 125, 103)
        } else {
            solid(192, 107, 79)
        };
    }
    if path.starts_with("dead_") && path.ends_with("coral_block") {
        return solid(130, 123, 119);
    }
    if path.starts_with("deepslate_") && path.ends_with("_ore") {
        return solid(80, 80, 82);
    }
    if path.ends_with("_ore") {
        return solid(125, 125, 125);
    }
    if path.starts_with("infested_") {
        return block_info(&path["infested_".len()..]);
    }
    guess(path)
}

/// Keyword fallback for blocks the table doesn't know (often modded).
fn guess(path: &str) -> BlockInfo {
    const PLANTS: [&str; 24] = [
        "flower", "sapling", "grass", "fern", "bush", "torch", "lantern", "rail", "lever", "button",
        "tulip", "orchid", "poppy", "dandelion", "allium", "bluet", "daisy", "rose", "lilac", "peony",
        "roots", "sprouts", "fungus", "petals",
    ];
    if PLANTS.iter().any(|p| path.contains(p)) || path.ends_with("_head") || path.ends_with("_skull") || path.contains("carpet") {
        return plant();
    }
    let has = |k: &str| path.contains(k);
    if has("water") {
        return WATER;
    }
    if has("lava") {
        return LAVA;
    }
    if has("leaves") || has("leaf") {
        return FOLIAGE;
    }
    if has("deepslate") {
        return solid(80, 80, 82);
    }
    if has("sandstone") {
        return solid(216, 203, 155);
    }
    if has("sand") {
        return solid(219, 207, 163);
    }
    if has("stone") || has("rock") || has("cobble") || has("slate") {
        return solid(125, 125, 125);
    }
    if has("dirt") || has("soil") || has("mud") {
        return solid(134, 96, 67);
    }
    if has("snow") {
        return solid(249, 254, 254);
    }
    if has("ice") {
        return solid(145, 183, 253);
    }
    if has("log") || has("wood") || has("stem") {
        return solid(151, 122, 73);
    }
    if has("plank") {
        return solid(162, 130, 78);
    }
    if has("glass") {
        return solid(175, 213, 219);
    }
    if has("brick") {
        return solid(150, 97, 83);
    }
    if has("moss") {
        return solid(89, 109, 45);
    }
    solid(128, 128, 128)
}

// ---------------------------------------------------------------- biome tints

/// Index into `TINTS`: one entry per group of biomes that share colours.
pub type BiomeTint = u8;

/// (grass, foliage, water)
const TINTS: [([u8; 3], [u8; 3], [u8; 3]); 22] = [
    ([145, 189, 89], [119, 171, 47], [63, 118, 228]),  // 0 default / plains
    ([121, 192, 90], [89, 174, 48], [63, 118, 228]),   // 1 forest
    ([136, 187, 103], [107, 169, 65], [63, 118, 228]), // 2 birch
    ([80, 122, 50], [89, 174, 48], [63, 118, 228]),    // 3 dark forest
    ([106, 112, 57], [106, 112, 57], [97, 123, 100]),  // 4 swamp
    ([106, 112, 57], [141, 177, 39], [58, 122, 106]),  // 5 mangrove swamp
    ([89, 201, 60], [48, 187, 11], [63, 118, 228]),    // 6 jungle
    ([100, 199, 63], [62, 184, 15], [63, 118, 228]),   // 7 sparse jungle
    ([134, 183, 131], [104, 164, 100], [63, 118, 228]), // 8 taiga
    ([128, 180, 151], [96, 161, 123], [61, 87, 214]),  // 9 snowy
    ([191, 183, 85], [174, 164, 42], [63, 118, 228]),  // 10 savanna / desert
    ([144, 129, 77], [158, 129, 77], [63, 118, 228]),  // 11 badlands
    ([85, 201, 63], [43, 187, 15], [63, 118, 228]),    // 12 mushroom fields
    ([131, 187, 109], [99, 165, 80], [14, 78, 207]),   // 13 meadow
    ([182, 219, 97], [182, 219, 97], [93, 183, 239]),  // 14 cherry grove
    ([138, 182, 137], [109, 163, 107], [63, 118, 228]), // 15 windswept / stony
    ([145, 189, 89], [119, 171, 47], [67, 213, 238]),  // 16 warm ocean
    ([145, 189, 89], [119, 171, 47], [69, 173, 242]),  // 17 lukewarm ocean
    ([145, 189, 89], [119, 171, 47], [61, 87, 214]),   // 18 cold ocean
    ([128, 180, 151], [96, 161, 123], [57, 56, 201]),  // 19 frozen ocean / river
    ([119, 130, 114], [135, 141, 118], [118, 136, 157]), // 20 pale garden
    ([145, 189, 89], [119, 171, 47], [63, 118, 228]),  // 21 nether / end (unused tints)
];

pub fn tint_color(t: BiomeTint, kind: Tint) -> [u8; 3] {
    let e = TINTS[(t as usize).min(TINTS.len() - 1)];
    match kind {
        Tint::Grass => e.0,
        Tint::Foliage => e.1,
        Tint::Water => e.2,
        Tint::None => [255, 255, 255],
    }
}

/// Tint group for a namespaced biome id; works on modded names by keyword.
pub fn biome_tint(name: &str) -> BiomeTint {
    let p = name.rsplit(':').next().unwrap_or(name);
    let has = |k: &str| p.contains(k);
    if has("mangrove") {
        5
    } else if has("swamp") || has("bayou") || has("marsh") {
        4
    } else if has("pale_garden") {
        20
    } else if has("dark_forest") {
        3
    } else if has("birch") {
        2
    } else if has("cherry") {
        14
    } else if has("sparse_jungle") || has("jungle_edge") {
        7
    } else if has("jungle") {
        6
    } else if has("mushroom") {
        12
    } else if has("badlands") || has("mesa") {
        11
    } else if has("desert") || has("savanna") {
        10
    } else if has("meadow") {
        13
    } else if has("lukewarm") {
        17
    } else if has("warm_ocean") {
        16
    } else if has("cold_ocean") {
        18
    } else if has("frozen_ocean") || has("frozen_river") {
        19
    } else if has("snow") || has("frozen") || has("ice") || has("grove") || has("jagged") || has("peaks") || has("tundra") {
        9
    } else if has("taiga") {
        8
    } else if has("windswept") || has("stony") || has("mountain") || has("hills") && has("gravel") {
        15
    } else if has("forest") {
        1
    } else if has("nether") || has("crimson") || has("warped") || has("soul") || has("basalt") || has("end") {
        21
    } else {
        0
    }
}

/// Tint group for a pre-1.18 numeric biome id.
pub fn legacy_biome_tint(id: i32) -> BiomeTint {
    match id {
        4 | 18 | 132 => 1,
        27 | 28 | 155 | 156 => 2,
        29 | 157 => 3,
        6 | 134 => 4,
        21 | 22 | 149 | 168 | 169 => 6,
        23 | 151 => 7,
        5 | 19 | 32 | 33 | 133 | 160 | 161 => 8,
        11 | 12 | 13 | 26 | 30 | 31 | 140 | 158 => 9,
        2 | 17 | 35 | 36 | 130 | 163 | 164 => 10,
        37 | 38 | 39 | 165 | 166 | 167 => 11,
        14 | 15 => 12,
        3 | 20 | 25 | 34 | 131 | 162 => 15,
        44 | 47 => 16,
        45 | 48 => 17,
        46 | 49 => 18,
        10 | 50 => 19,
        8 | 9 => 21,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_and_derived_blocks() {
        assert_eq!(block_info("minecraft:air").kind, Kind::Air);
        assert_eq!(block_info("minecraft:water").kind, Kind::Water);
        assert_eq!(block_info("minecraft:grass_block").tint, Tint::Grass);
        assert_eq!(block_info("minecraft:oak_leaves").tint, Tint::Foliage);
        assert_eq!(block_info("minecraft:spruce_leaves").tint, Tint::None);
        assert_eq!(block_info("minecraft:oak_stairs").rgb, [162, 130, 78]);
        assert_eq!(block_info("minecraft:dark_oak_log").rgb, [79, 50, 24]);
        assert_eq!(block_info("minecraft:stone_brick_slab").rgb, [122, 121, 122]);
        assert_eq!(block_info("minecraft:light_blue_wool").rgb, [58, 175, 217]);
        assert_eq!(block_info("minecraft:blue_wool").rgb, [53, 57, 157]);
        assert_eq!(block_info("minecraft:cyan_terracotta").rgb, TERRACOTTA[9]);
        assert_eq!(block_info("minecraft:waxed_weathered_cut_copper").rgb, [108, 153, 110]);
        assert_eq!(block_info("minecraft:poppy").kind, Kind::Plant);
        assert_eq!(block_info("minecraft:oak_button").kind, Kind::Plant);
        assert_eq!(block_info("terralith:volcanic_rock").rgb, [125, 125, 125]);
    }

    #[test]
    fn biome_groups() {
        assert_eq!(biome_tint("minecraft:mangrove_swamp"), 5);
        assert_eq!(biome_tint("minecraft:swamp"), 4);
        assert_eq!(biome_tint("minecraft:snowy_taiga"), 9);
        assert_eq!(biome_tint("minecraft:old_growth_pine_taiga"), 8);
        assert_eq!(biome_tint("minecraft:deep_lukewarm_ocean"), 17);
        assert_eq!(biome_tint("minecraft:plains"), 0);
        assert_eq!(legacy_biome_tint(6), 4);
    }
}
