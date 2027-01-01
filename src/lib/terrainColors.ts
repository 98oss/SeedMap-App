/** Natural ground colours for the 3D view, by biome key (cubiomes names,
 *  old and new), so land reads like the game rather than the 2D map's
 *  abstract biome palette. Rules are checked in order; the first match wins. */
type RGB = [number, number, number];

const hex = (h: string): RGB => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];

const RULES: [RegExp, string][] = [
  [/warm_ocean|lukewarm/, "#cfc393"],
  [/ocean/, "#8f8a6c"],
  [/frozen_river/, "#c9d3da"],
  [/river/, "#8d8b6e"],
  [/snowy_beach|cold_beach/, "#e6ebee"],
  [/stony_shore|stone_shore|stone_beach/, "#8a8985"],
  [/beach/, "#dccd98"],
  [/desert/, "#d8c88f"],
  [/eroded_badlands|mesa_bryce/, "#c3723f"],
  [/wooded_badlands|mesa_plateau_f|wooded_mesa/, "#a87443"],
  [/badlands|mesa/, "#b8683c"],
  [/stony_peaks/, "#8d8c89"],
  [/ice_spikes|frozen_peaks|jagged_peaks|snowy_slopes|grove|snowy_plains|snowy_tundra|ice_plains|ice_mountains|frozen/, "#edf1f4"],
  [/snowy_taiga|cold_taiga/, "#dfe7ea"],
  [/mushroom/, "#7d7082"],
  [/mangrove/, "#566f30"],
  [/swamp/, "#5d6d3a"],
  [/bamboo/, "#62b03a"],
  [/sparse_jungle|jungle_edge/, "#5aa63c"],
  [/jungle/, "#46a033"],
  [/pale_garden/, "#b4bab1"],
  [/dark_forest|roofed/, "#3f6a2a"],
  [/cherry/, "#e2b2c7"],
  [/birch/, "#79a75b"],
  [/flower_forest/, "#6fac4d"],
  [/old_growth_pine|old_growth_spruce|giant_tree|giant_spruce|redwood|mega_taiga/, "#5b7f46"],
  [/taiga/, "#5f8a4f"],
  [/forest/, "#5b9841"],
  [/windswept_gravelly|gravelly_mountains|extreme_hills\+|gravel/, "#8d8983"],
  [/windswept|extreme_hills|mountains|stony/, "#7e9762"],
  [/savanna/, "#aaa552"],
  [/meadow/, "#86b85f"],
  [/plains/, "#8ab25e"],
  [/end|the_void/, "#d9d99d"],
];

const cache = new Map<string, RGB>();

export function groundColor(key: string): RGB {
  let c = cache.get(key);
  if (!c) {
    const rule = RULES.find(([re]) => re.test(key));
    c = hex(rule ? rule[1] : "#7fb05a");
    cache.set(key, c);
  }
  return c;
}

export const STONE: RGB = hex("#807f7b");
export const SNOW: RGB = hex("#f1f4f6");
export const SEABED: RGB = hex("#9c957a");
export const END_STONE: RGB = hex("#d9d99d");

/** Keeps its own colour on steep slopes (sand, terracotta and snow show on cliffs too). */
export function rocky(key: string): boolean {
  return !/desert|badlands|mesa|snow|frozen|ice|grove|peaks|slopes|end/.test(key);
}

export function mix(a: RGB, b: RGB, t: number): RGB {
  const k = Math.min(1, Math.max(0, t));
  return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
}
