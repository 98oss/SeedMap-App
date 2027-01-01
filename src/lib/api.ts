import { Channel, invoke } from "@tauri-apps/api/core";

export type Dim = "overworld" | "nether" | "end";

export type StructureKind =
  | "village" | "desert_pyramid" | "jungle_temple" | "swamp_hut" | "igloo" | "outpost"
  | "mansion" | "monument" | "ocean_ruin" | "shipwreck" | "buried_treasure" | "ruined_portal"
  | "ancient_city" | "trail_ruins" | "trial_chambers" | "abandoned_camp" | "ruined_portal_nether" | "fortress"
  | "bastion" | "end_city" | "end_gateway";

/** Seeds travel as strings: JS numbers cannot hold 64-bit integers exactly. */
export interface World {
  mc: number;
  largeBiomes: boolean;
  dim: Dim;
  seed: string;
}

/** `label` names the patch releases an entry covers too, such as "26.4 and 26.4.1". */
export interface VersionInfo { id: number; name: string; label: string; noise_based: boolean }
/** Spawners the seed decides: dungeon spawners depend on caves, so they aren't here. */
export type Spawner = "blaze" | "silverfish" | "cave_spider" | "trial";
export type NearbyTarget =
  | { type: "biome"; id: number }
  | { type: "structure"; kind: StructureKind }
  | { type: "stronghold" }
  | { type: "spawner"; spawner: Spawner };
export interface Found { x: number; z: number; distance: number }

/** The 3D view's grid: n×n samples `step` blocks apart from block (x0, z0). */
export interface Terrain { x0: number; z0: number; step: number; n: number; heights: Int16Array; biomes: Uint8Array }
export function readTerrain(buf: ArrayBuffer): Terrain {
  const v = new DataView(buf);
  const [x0, z0, step, n] = [0, 4, 8, 12].map((o) => v.getInt32(o, true));
  const cells = n * n;
  const heights = new Int16Array(cells);
  for (let i = 0; i < cells; i++) heights[i] = v.getInt16(16 + i * 2, true);
  const biomes = new Uint8Array(buf, 16 + cells * 2, cells);
  return { x0, z0, step, n, heights, biomes };
}
/** A main-island End gateway. `exit` is the outer gateway's [x, z, ground y], null before 1.13. */
export interface EndGateway { x: number; z: number; exit: [number, number, number] | null; builtIsland: boolean }
export interface BiomeInfo { id: number; key: string; name: string; color: [number, number, number]; dimension: number }
export interface StructureTypeInfo { kind: StructureKind; name: string; dim: Dim; regionBlocks: number }
export interface Rect { x0: number; z0: number; x1: number; z1: number }
export interface KindResult {
  kind: StructureKind;
  hits: [number, number][];
  tooMany: boolean;
  /** End Cities only, one per hit: where the city's End Ship is, or null. */
  ships?: ([number, number] | null)[];
}

export interface Place { dim: Dim; x: number; y: number; z: number }
export interface PlayerInfo {
  uuid: string;
  name: string | null;
  /** The singleplayer owner of the world. */
  owner: boolean;
  pos: Place | null;
  respawn: Place | null;
  death: Place | null;
}
export interface WorldInfo {
  name: string;
  path: string;
  seed: string | null;
  versionName: string | null;
  mc: number | null;
  dataVersion: number | null;
  largeBiomes: boolean;
  spawn: [number, number, number] | null;
  dims: { dim: Dim; regions: number }[];
  players: PlayerInfo[];
  warnings: string[];
  terrainSupported: boolean;
  isServer: boolean;
}
export interface OpenedWorld { id: number; info: WorldInfo }
export interface LocalWorld { name: string; path: string; source: string; versionName: string | null; lastPlayed: number }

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
  /** The five nearest; a newer search makes this one fail with "cancelled". */
  findNearby: (world: World, target: NearbyTarget, x: number, z: number, y: number) =>
    invoke<Found[]>("find_nearby", { world, target, x, z, y }),
  cancelNearby: () => invoke<void>("cancel_nearby"),
  /** Raw bytes; read with `readTerrain`. */
  terrain3d: (world: World, x: number, z: number, size: number, y: number) =>
    invoke<ArrayBuffer>("terrain_3d", { world, x, z, size, y }),
  endGateways: (world: World) => invoke<EndGateway[]>("get_end_gateways", { world }),
  spawn: (world: World, exact: boolean) => invoke<[number, number]>("get_spawn", { world, exact }),
  exportPng: (world: World, rect: Rect, y: number, maxPx: number, path: string) =>
    invoke<[number, number, number]>("export_png", { world, rect, y, maxPx, path }),
  startSearch: (request: SearchRequest, onEvent: (e: SearchEvent) => void) => {
    const ch = new Channel<SearchEvent>();
    ch.onmessage = onEvent;
    return invoke<number>("start_search", { request, onEvent: ch });
  },
  cancelSearch: (id: number) => invoke<void>("cancel_search", { id }),
  findLocalWorlds: () => invoke<LocalWorld[]>("find_local_worlds"),
  openWorld: (path: string) => invoke<OpenedWorld>("open_world", { path }),
  closeWorld: (id: number) => invoke<void>("close_world", { id }),
};

export const TILE_BASE = navigator.userAgent.includes("Windows") ? "http://tile.localhost/" : "tile://localhost/";

export function biomeTileUrl(w: World, y: number, shading: boolean) {
  return `${TILE_BASE}biome/${w.mc}/${w.largeBiomes ? 1 : 0}/${w.dim}/${w.seed}/${y}/${shading ? 1 : 0}/{z}/{x}/{y}.png`;
}

export function slimeTileUrl(w: World) {
  return `${TILE_BASE}slime/${w.seed}/{z}/{x}/{y}.png`;
}

export function terrainTileUrl(id: number, dim: Dim) {
  return `${TILE_BASE}terrain/${id}/${dim}/{z}/{x}/{y}.png`;
}

export function exploredTileUrl(id: number, dim: Dim) {
  return `${TILE_BASE}explored/${id}/${dim}/{z}/{x}/{y}.png`;
}

/** Display name for a player: their name, or a short id. */
export function playerName(p: PlayerInfo) {
  return p.name ?? (p.owner ? "You" : `Player ${p.uuid.slice(0, 8)}`);
}

export const fmt = new Intl.NumberFormat("en-US");
