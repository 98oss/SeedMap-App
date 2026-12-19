import { Channel, invoke } from "@tauri-apps/api/core";

export type Dim = "overworld" | "nether" | "end";

export type StructureKind =
  | "village" | "desert_pyramid" | "jungle_temple" | "swamp_hut" | "igloo" | "outpost"
  | "mansion" | "monument" | "ocean_ruin" | "shipwreck" | "buried_treasure" | "ruined_portal"
  | "ancient_city" | "trail_ruins" | "trial_chambers" | "abandoned_camp" | "ruined_portal_nether" | "fortress"
  | "bastion" | "end_city";

/** Seeds travel as strings: JS numbers cannot hold 64-bit integers exactly. */
export interface World {
  mc: number;
  largeBiomes: boolean;
  dim: Dim;
  seed: string;
}

export interface VersionInfo { id: number; name: string; noise_based: boolean }
export interface BiomeInfo { id: number; key: string; name: string; color: [number, number, number]; dimension: number }
export interface StructureTypeInfo { kind: StructureKind; name: string; dim: Dim; regionBlocks: number }
export interface Rect { x0: number; z0: number; x1: number; z1: number }
export interface KindResult { kind: StructureKind; hits: [number, number][]; tooMany: boolean }

export type Criterion =
  | { type: "structure"; kind: StructureKind; x: number; z: number; radius: number; count: number }
  | { type: "biome"; biome: number; x: number; z: number; radius: number }
  | { type: "spawn_biome"; biome: number };

export type SearchMode =
  | { type: "random" }
  | { type: "sequential"; start: string }
  | { type: "list"; seeds: string[] };

export interface SearchRequest {
  mc: number;
  largeBiomes: boolean;
  criteria: Criterion[];
  mode: SearchMode;
  maxResults: number;
}

export type SearchEvent =
  | { event: "progress"; checked: number; found: number; seedsPerSec: number; done: boolean }
  | { event: "result"; seed: string }
  | { event: "error"; message: string };

export const api = {
  versions: () => invoke<VersionInfo[]>("get_versions"),
  biomes: (mc: number) => invoke<BiomeInfo[]>("get_biomes", { mc }),
  structureTypes: (mc: number) => invoke<StructureTypeInfo[]>("get_structure_types", { mc }),
  parseSeed: (text: string) => invoke<string>("parse_seed_text", { text }),
  randomSeed: () => invoke<string>("random_seed"),
  biomeAt: (world: World, x: number, z: number, y: number) =>
    invoke<{ id: number; name: string }>("biome_at", { world, x, z, y }),
  structures: (world: World, rect: Rect, kinds: StructureKind[]) =>
    invoke<KindResult[]>("get_structures", { world, rect, kinds }),
  strongholds: (world: World) => invoke<[number, number][]>("get_strongholds", { world }),
  spawn: (world: World, exact: boolean) => invoke<[number, number]>("get_spawn", { world, exact }),
  exportPng: (world: World, rect: Rect, y: number, maxPx: number, path: string) =>
    invoke<[number, number, number]>("export_png", { world, rect, y, maxPx, path }),
  startSearch: (request: SearchRequest, onEvent: (e: SearchEvent) => void) => {
    const ch = new Channel<SearchEvent>();
    ch.onmessage = onEvent;
    return invoke<number>("start_search", { request, onEvent: ch });
  },
  cancelSearch: (id: number) => invoke<void>("cancel_search", { id }),
};

export const TILE_BASE = navigator.userAgent.includes("Windows") ? "http://tile.localhost/" : "tile://localhost/";

export function biomeTileUrl(w: World, y: number, shading: boolean) {
  return `${TILE_BASE}biome/${w.mc}/${w.largeBiomes ? 1 : 0}/${w.dim}/${w.seed}/${y}/${shading ? 1 : 0}/{z}/{x}/{y}.png`;
}

export function slimeTileUrl(w: World) {
  return `${TILE_BASE}slime/${w.seed}/{z}/{x}/{y}.png`;
}

export const fmt = new Intl.NumberFormat("en-US");
