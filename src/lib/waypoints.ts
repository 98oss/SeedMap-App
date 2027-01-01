import { useCallback, useEffect, useState } from "react";
import type { Dim } from "./api";

export interface Waypoint {
  id: string;
  name: string;
  dim: Dim;
  x: number;
  /** Optional: /tp keeps the player's height (~) when it's unknown. */
  y: number | null;
  z: number;
  color: string;
  visible: boolean;
  created: number;
  /** The map opens here when this seed loads. At most one per seed. */
  home?: boolean;
}

/** Distinct on the biome map and from each other. */
export const WAYPOINT_COLORS = [
  "#e5534b", "#f08c3a", "#f2c94c", "#7bd35a", "#2fa66b",
  "#3cc5d6", "#4a6cf0", "#9b6cf0", "#e86fb0", "#e7e2d6",
];

export const DIM_NAMES: Record<Dim, string> = { overworld: "Overworld", nether: "Nether", end: "End" };

const keyFor = (seed: string) => `seedmap:waypoints:${seed}`;

function read(seed: string): Waypoint[] {
  try {
    const v = JSON.parse(localStorage.getItem(keyFor(seed)) ?? "[]");
    if (!Array.isArray(v)) return [];
    return v.filter(
      (w): w is Waypoint =>
        w && typeof w.id === "string" && typeof w.name === "string" && Number.isFinite(w.x) && Number.isFinite(w.z) &&
        (w.dim === "overworld" || w.dim === "nether" || w.dim === "end"),
    );
  } catch {
    return [];
  }
}

/** The seed's home waypoint, read straight from storage (for a seed that isn't loaded yet). */
export function homeOf(seed: string): Waypoint | null {
  return read(seed).find((w) => w.home) ?? null;
}

export function tpCommand(w: { x: number; y: number | null; z: number }) {
  return `/tp @s ${w.x} ${w.y ?? "~"} ${w.z}`;
}

/** Waypoints are saved per seed: one list for the world, each waypoint in its own dimension. */
export function useWaypoints(seed: string) {
  const [list, setList] = useState<Waypoint[]>(() => read(seed));
  const [loaded, setLoaded] = useState(seed);

  if (loaded !== seed) {
    setLoaded(seed);
    setList(read(seed));
  }

  useEffect(() => {
    if (!seed || loaded !== seed) return;
    try {
      if (list.length === 0) localStorage.removeItem(keyFor(seed));
      else localStorage.setItem(keyFor(seed), JSON.stringify(list));
    } catch {
      /* storage full: waypoints just won't persist */
    }
  }, [list, seed, loaded]);

  const add = useCallback((w: Pick<Waypoint, "dim" | "x" | "z"> & Partial<Waypoint>) => {
    const id = crypto.randomUUID();
    setList((l) => {
      const n = l.length + 1;
      return [...l, {
        id, name: `Waypoint ${n}`, y: null, color: WAYPOINT_COLORS[(n - 1) % WAYPOINT_COLORS.length],
        visible: true, created: Date.now(), ...w,
      } as Waypoint];
    });
    return id;
  }, []);
  const update = useCallback((id: string, patch: Partial<Waypoint>) => setList((l) => l.map((w) => (w.id === id ? { ...w, ...patch } : w))), []);
  const remove = useCallback((id: string) => setList((l) => l.filter((w) => w.id !== id)), []);
  const setAllVisible = useCallback((dim: Dim, visible: boolean) => setList((l) => l.map((w) => (w.dim === dim ? { ...w, visible } : w))), []);
  /** Make `id` the home, or clear the home with null. */
  const setHome = useCallback((id: string | null) => setList((l) => l.map((w) => ({ ...w, home: w.id === id ? true : undefined }))), []);
  const home = list.find((w) => w.home) ?? null;

  return { list, home, add, update, remove, setAllVisible, setHome };
}

export type WaypointStore = ReturnType<typeof useWaypoints>;
