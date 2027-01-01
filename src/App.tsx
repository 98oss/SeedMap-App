import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Flag, Info, Layers, Search } from "lucide-react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  api, type BiomeInfo, type Dim, type OpenedWorld, type Place, type StructureKind, type StructureTypeInfo,
  type VersionInfo, type World,
} from "./lib/api";
import { load, loadArray, save } from "./lib/persist";
import { MapView, type LayerStatus, type MapHandle } from "./components/MapView";
import { WorldPanel } from "./components/WorldPanel";
import { SavedWorld } from "./components/SavedWorld";
import { SearchPanel } from "./components/SearchPanel";
import { UpdateBanner, UpdatesSection } from "./components/Updates";
import { useUpdater } from "./lib/updater";
import { homeOf, useWaypoints, type Waypoint } from "./lib/waypoints";
import { WaypointsPanel } from "./components/WaypointsPanel";
import { NearbySearch } from "./components/NearbySearch";

// three.js is large, so the 3D view loads the first time it opens.
const Terrain3D = lazy(() => import("./components/Terrain3D"));

export type YMode = "surface" | "sea" | "deep";

export interface Settings {
  seedText: string;
  seed: string;
  mc: number;
  dim: Dim;
  largeBiomes: boolean;
  yMode: YMode;
  shading: boolean;
  layers: StructureKind[];
  slime: boolean;
  strongholds: boolean;
  spawn: boolean;
  /** Folder of the opened save, reopened on launch. */
  worldPath?: string;
  savedTerrain: boolean;
  savedExplored: boolean;
  savedPlayers: boolean;
  /** Hatch the chunks marked as searched. */
  searched: boolean;
  /** Hide End Cities without a ship. */
  endShipsOnly: boolean;
  /** Draw waypoints on the map. */
  waypoints: boolean;
  /** The End's main-island gateways and where they lead. */
  gateways: boolean;
  /** Look for a newer release on GitHub a few seconds after launch. */
  autoUpdate: boolean;
  /** Bumped when a release should move saved settings to new defaults. */
  schema?: number;
}

const DEFAULTS: Settings = {
  seedText: "",
  seed: "",
  mc: 0,
  dim: "overworld",
  largeBiomes: false,
  yMode: "surface",
  shading: true,
  layers: ["village", "outpost", "mansion", "monument", "ancient_city", "abandoned_camp", "desert_pyramid", "jungle_temple", "swamp_hut", "igloo", "fortress", "bastion", "end_city", "end_gateway"],
  slime: false,
  strongholds: true,
  spawn: true,
  savedTerrain: true,
  savedExplored: true,
  savedPlayers: true,
  searched: true,
  waypoints: true,
  gateways: true,
  endShipsOnly: false,
  autoUpdate: true,
};

/** v2: world generation now reaches 26.x, so saved settings move to the newest version once. */
const SCHEMA = 2;

const Y_LEVEL: Record<YMode, number> = { surface: 320, sea: 63, deep: -40 };

type Tab = "world" | "waypoints" | "search" | "about";

export default function App() {
  const [settings, setSettings] = useState<Settings>(() => load("settings", DEFAULTS));
  const [versions, setVersions] = useState<VersionInfo[]>([]);
  const [structureTypes, setStructureTypes] = useState<StructureTypeInfo[]>([]);
  const [biomes, setBiomes] = useState<BiomeInfo[]>([]);
  const [status, setStatus] = useState<LayerStatus>({});
  const [recent, setRecent] = useState<string[]>(() => loadArray("recent", []));
  const [tab, setTab] = useState<Tab | null>("world");
  const [toast, setToast] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [opened, setOpened] = useState<OpenedWorld | null>(null);
  const [opening, setOpening] = useState(false);
  const [view3d, setView3d] = useState<{ x: number; z: number } | null>(null);
  const mapRef = useRef<MapHandle>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 3200);
  }, []);

  const update = useCallback((patch: Partial<Settings>) => setSettings((s) => ({ ...s, ...patch })), []);
  const updater = useUpdater(settings.autoUpdate);
  const waypoints = useWaypoints(settings.seed);
  const [editingWaypoint, setEditingWaypoint] = useState<string | null>(null);

  const addWaypoint = useCallback(
    (x: number, z: number) => {
      const id = waypoints.add({ dim: settings.dim, x, z });
      setTab("waypoints");
      setEditingWaypoint(id);
    },
    [waypoints, settings.dim],
  );

  function addWaypointHere() {
    const at = mapRef.current?.pinned() ?? mapRef.current?.center();
    if (at) addWaypoint(at.x, at.z);
  }

  function goToWaypoint(w: Waypoint, zoom?: number) {
    if (w.dim !== settings.dim) update({ dim: w.dim });
    setTimeout(() => mapRef.current?.goTo(w.x + 0.5, w.z + 0.5, zoom), 50);
  }

  /** Seed the map was last centred for, so home only takes over when a seed loads. */
  const centredFor = useRef<string | null>(null);

  useEffect(() => save("settings", settings), [settings]);
  useEffect(() => save("recent", recent), [recent]);

  // Versions, and a seed on first launch.
  useEffect(() => {
    api.versions().then((vs) => {
      setVersions(vs);
      setSettings((s) => {
        if (s.schema !== SCHEMA) {
          const layers = s.layers.includes("abandoned_camp") ? s.layers : [...s.layers, "abandoned_camp" as StructureKind];
          return { ...s, mc: vs[0].id, layers, schema: SCHEMA };
        }
        return vs.some((v) => v.id === s.mc) ? s : { ...s, mc: vs[0].id };
      });
    });
    if (!settings.seed) {
      api.randomSeed().then((seed) => update({ seed, seedText: seed }));
    }
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!settings.mc) return;
    api.structureTypes(settings.mc).then(setStructureTypes);
    api.biomes(settings.mc).then(setBiomes);
  }, [settings.mc]);

  const version = versions.find((v) => v.id === settings.mc);
  const world: World = useMemo(
    () => ({ mc: settings.mc, largeBiomes: settings.dim === "overworld" && settings.largeBiomes, dim: settings.dim, seed: settings.seed }),
    [settings.mc, settings.largeBiomes, settings.dim, settings.seed],
  );
  const y = version?.noise_based && settings.dim === "overworld" ? Y_LEVEL[settings.yMode] : 0;
  const shading = settings.shading && !!version?.noise_based && settings.dim === "overworld";

  const applySeedText = useCallback(
    async (text: string) => {
      const trimmed = text.trim();
      if (!trimmed) return;
      try {
        const seed = await api.parseSeed(trimmed);
        update({ seed, seedText: trimmed });
        setRecent((r) => [trimmed, ...r.filter((x) => x !== trimmed)].slice(0, 8));
      } catch (e) {
        notify(String(e));
      }
    },
    [update, notify],
  );

  async function randomSeed() {
    const seed = await api.randomSeed();
    applySeedText(seed);
  }

  // ---------- saved worlds ----------
  const applyWorld = useCallback(
    (o: OpenedWorld) => {
      const info = o.info;
      if (!info.seed) return;
      update({ seed: info.seed, seedText: info.seed, largeBiomes: info.largeBiomes, ...(info.mc ? { mc: info.mc } : {}) });
    },
    [update],
  );

  const openWorld = useCallback(
    async (path: string, opts: { apply: boolean } = { apply: true }) => {
      setOpening(true);
      try {
        const o = await api.openWorld(path);
        setOpened(o);
        update({ worldPath: o.info.path });
        if (opts.apply) {
          applyWorld(o);
          // Start at the seed's home, else where the owner (or first player) stands, else at spawn.
          const home = o.info.seed ? homeOf(o.info.seed) : null;
          const pl = o.info.players.find((p) => p.owner && p.pos) ?? o.info.players.find((p) => p.pos);
          const at = home
            ? { dim: home.dim, x: home.x + 0.5, z: home.z + 0.5 }
            : pl?.pos ?? (o.info.spawn ? { dim: "overworld" as Dim, x: o.info.spawn[0], z: o.info.spawn[2] } : null);
          if (o.info.seed) centredFor.current = o.info.seed;
          if (at) {
            update({ dim: at.dim });
            setTimeout(() => mapRef.current?.goTo(at.x, at.z, -1), 50);
          }
          notify(`Opened ${o.info.name}`);
        }
      } catch (e) {
        notify(`Couldn't open that world: ${e}`);
        if (!opts.apply) update({ worldPath: undefined });
      } finally {
        setOpening(false);
      }
    },
    [update, applyWorld, notify],
  );

  async function pickWorldFolder() {
    const path = await openDialog({ directory: true, title: "Open a Minecraft world or server folder" });
    if (typeof path === "string") openWorld(path);
  }

  function closeWorld() {
    if (opened) api.closeWorld(opened.id);
    setOpened(null);
    update({ worldPath: undefined });
  }

  function goToPlace(place: Place) {
    if (place.dim !== settings.dim) update({ dim: place.dim });
    setTimeout(() => mapRef.current?.goTo(place.x, place.z, -1), 50);
  }

  // Reopen the last world on launch without touching the seed.
  useEffect(() => {
    if (settings.worldPath) openWorld(settings.worldPath, { apply: false });
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Drop a world folder (or its level.dat) on the window to open it.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        if (e.payload.type === "drop" && e.payload.paths.length > 0) openWorld(e.payload.paths[0]);
      })
      .then((u) => (unlisten = u));
    return () => unlisten?.();
  }, [openWorld]);

  const worldMatches =
    !!opened?.info.seed &&
    opened.info.seed === settings.seed &&
    (opened.info.mc == null || opened.info.mc === settings.mc) &&
    opened.info.largeBiomes === settings.largeBiomes;
  const saved = useMemo(() => (opened ? { id: opened.id, info: opened.info, matches: worldMatches } : null), [opened, worldMatches]);

  async function exportView() {
    if (!mapRef.current) return;
    const rect = mapRef.current.rect();
    const path = await saveDialog({
      defaultPath: `seedmap-${settings.seed}-${settings.dim}.png`,
      filters: [{ name: "PNG image", extensions: ["png"] }],
    });
    if (!path) return;
    setExporting(true);
    try {
      const [w, h, scale] = await api.exportPng(world, rect, y, 4096, path);
      notify(`Exported ${w}×${h} map at 1:${scale}`);
    } catch (e) {
      notify(`Export failed: ${e}`);
    } finally {
      setExporting(false);
    }
  }

  // Keyboard: Ctrl+F opens seed search, Ctrl+L focuses the seed.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      if (e.key === "f") {
        e.preventDefault();
        setTab("search");
      } else if (e.key === "l") {
        e.preventDefault();
        setTab("world");
        setTimeout(() => (document.getElementById("seed") as HTMLInputElement | null)?.select(), 0);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const railButton = (t: Tab, label: string, Icon: typeof Layers) => (
    <button
      key={t}
      aria-label={label}
      title={label}
      aria-pressed={tab === t}
      onClick={() => setTab(tab === t ? null : t)}
      className={`relative grid h-11 w-11 place-items-center rounded-[10px] transition-colors ${
        tab === t ? "bg-stone text-bone" : "text-ash hover:bg-slab hover:text-bone"
      }`}
    >
      {tab === t && <span className="absolute -left-[9px] top-2.5 h-6 w-[3px] rounded-r bg-lapis" />}
      <Icon size={19} />
      {t === "about" && updater.state.kind === "available" && (
        <span className="absolute right-2 top-2 h-2 w-2 rounded-full bg-glow ring-2 ring-deepslate" />
      )}
    </button>
  );

  const ready = !!settings.seed && !!settings.mc;
  // The 3D view covers the Overworld and End from 1.9 (the Nether has a roof).
  const v19 = versions.find((v) => v.name === "1.9")?.id ?? Infinity;
  const can3d = settings.dim !== "nether" && settings.mc >= v19;
  useEffect(() => {
    if (!can3d) setView3d(null);
  }, [can3d]);

  // A seed with a home waypoint opens there: on launch, and whenever the seed changes.
  useEffect(() => {
    if (!ready || centredFor.current === settings.seed) return;
    centredFor.current = settings.seed;
    const home = homeOf(settings.seed);
    if (home) goToWaypoint(home, -1);
  }, [ready, settings.seed]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="flex h-full">
      <nav className="flex w-[60px] flex-none flex-col items-center gap-1.5 border-r border-stone bg-deepslate py-3" aria-label="Panels">
        <img src="/app-icon.png" alt="" className="mb-3 h-8 w-8" />
        {railButton("world", "Map", Layers)}
        {railButton("waypoints", "Waypoints", Flag)}
        {railButton("search", "Find seeds", Search)}
        <div className="flex-1" />
        {railButton("about", "About", Info)}
      </nav>

      {tab && (
        <aside className="panel-scroll w-[340px] flex-none overflow-y-auto border-r border-stone bg-deepslate">
          {tab === "world" && (
            <WorldPanel
              savedWorld={
                <SavedWorld
                  opened={opened}
                  opening={opening}
                  matches={worldMatches}
                  terrain={settings.savedTerrain}
                  explored={settings.savedExplored}
                  players={settings.savedPlayers}
                  setLayer={(l) => update({
                    ...(l.terrain !== undefined ? { savedTerrain: l.terrain } : {}),
                    ...(l.explored !== undefined ? { savedExplored: l.explored } : {}),
                    ...(l.players !== undefined ? { savedPlayers: l.players } : {}),
                  })}
                  pickFolder={pickWorldFolder}
                  open={(path) => openWorld(path)}
                  reload={() => opened && openWorld(opened.info.path, { apply: false })}
                  close={closeWorld}
                  useWorldSettings={() => opened && applyWorld(opened)}
                  goTo={goToPlace}
                />
              }
              settings={settings}
              update={update}
              versions={versions}
              structureTypes={structureTypes}
              status={status}
              recent={recent}
              applySeedText={applySeedText}
              randomSeed={randomSeed}
              exportView={exportView}
              startMarking={() => mapRef.current?.startMarking()}
              exporting={exporting}
              notify={notify}
            />
          )}
          {tab === "waypoints" && (
            <WaypointsPanel
              store={waypoints}
              dim={settings.dim}
              show={settings.waypoints}
              setShow={(v) => update({ waypoints: v })}
              editing={editingWaypoint}
              setEditing={setEditingWaypoint}
              addHere={addWaypointHere}
              goTo={goToWaypoint}
              notify={notify}
            />
          )}
          <div hidden={tab !== "search"}>
            <SearchPanel
              mc={settings.mc}
              versionName={version?.name ?? ""}
              largeBiomes={settings.largeBiomes}
              structureTypes={structureTypes}
              biomes={biomes}
              mapCenter={() => mapRef.current?.center() ?? { x: 0, z: 0 }}
              openSeed={(seed) => applySeedText(seed)}
              notify={notify}
            />
          </div>
          {tab === "about" && (
            <About updates={<UpdatesSection updater={updater} auto={settings.autoUpdate} setAuto={(autoUpdate) => update({ autoUpdate })} />} />
          )}
        </aside>
      )}

      <main className="relative min-w-0 flex-1">
        {ready ? (
          <MapView
            ref={mapRef}
            world={world}
            y={y}
            shading={shading}
            layers={settings.layers}
            structureTypes={structureTypes}
            biomes={biomes}
            showSlime={settings.slime}
            showStrongholds={settings.strongholds}
            showSpawn={settings.spawn}
            showGateways={settings.gateways}
            saved={saved}
            showTerrain={settings.savedTerrain}
            showExplored={settings.savedExplored}
            showPlayers={settings.savedPlayers}
            showSearched={settings.searched}
            endShipsOnly={settings.endShipsOnly}
            waypoints={waypoints.list}
            showWaypoints={settings.waypoints}
            onAddWaypoint={addWaypoint}
            onView3D={can3d ? (x, z) => setView3d({ x, z }) : undefined}
            onGoHome={() => waypoints.home && goToWaypoint(waypoints.home, Math.max(mapRef.current?.zoom() ?? -1, -1))}
            onEditWaypoint={(id) => {
              setTab("waypoints");
              setEditingWaypoint(id);
            }}
            onStatus={setStatus}
            onNotify={notify}
          />
        ) : (
          <div className="grid h-full place-items-center text-ash">Loading world generator…</div>
        )}
        {ready && view3d && (
          <Suspense fallback={<div className="absolute inset-0 z-[700] grid place-items-center bg-void text-ash">Loading the 3D view…</div>}>
            <Terrain3D
              world={world}
              y={y}
              biomes={biomes}
              at={view3d}
              layers={settings.layers}
              structureTypes={structureTypes}
              waypoints={waypoints.list}
              showWaypoints={settings.waypoints}
              onClose={() => setView3d(null)}
            />
          </Suspense>
        )}
        {ready && (
          <NearbySearch
            world={world}
            y={y}
            biomes={biomes}
            structureTypes={structureTypes}
            origin={() => {
              const pin = mapRef.current?.pinned();
              if (pin) return { ...pin, pin: true };
              const c = mapRef.current?.center();
              return c ? { ...c, pin: false } : null;
            }}
            goTo={(x, z) => mapRef.current?.pinAt(x, z)}
          />
        )}
        <UpdateBanner updater={updater} showNotes={() => setTab("about")} />
        {toast && (
          <div role="status" className="absolute left-1/2 top-4 z-[600] -translate-x-1/2 rounded-[10px] border border-stone bg-deepslate px-4 py-2 text-sm shadow-xl shadow-black/40">
            {toast}
          </div>
        )}
      </main>
    </div>
  );
}

function About({ updates }: { updates: ReactNode }) {
  return (
    <div className="text-[14px] leading-relaxed">
      <div className="px-5 pb-4 pt-5">
        <h1 className="text-[26px] font-bold leading-tight">SeedMap</h1>
        <p className="mt-2 text-ash">Biomes and structures for every Minecraft Java Edition seed, from Beta 1.7 to 26.4.1. Everything is generated on this computer.</p>
      </div>
      {updates}
      <div className="border-t border-stone px-5 py-4">
      <h2 className="font-semibold">Shortcuts</h2>
      <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 text-[13px]">
        <dt className="tnum text-bone">Ctrl L</dt><dd className="text-ash">Edit the seed</dd>
        <dt className="tnum text-bone">Ctrl K</dt><dd className="text-ash">Find a biome, spawner or structure nearby</dd>
        <dt className="tnum text-bone">Ctrl F</dt><dd className="text-ash">Find seeds</dd>
        <dt className="tnum text-bone">+ and −</dt><dd className="text-ash">Zoom the map</dd>
        <dt className="tnum text-bone">Arrow keys</dt><dd className="text-ash">Pan the map</dd>
        <dt className="tnum text-bone">Space</dt><dd className="text-ash">Move the map while marking searched areas</dd>
        <dt className="tnum text-bone">Ctrl Z</dt><dd className="text-ash">Undo marking</dd>
        <dt className="text-bone">Right-click the map</dt><dd className="text-ash">Add a waypoint or drop the pin</dd>
        <dt className="text-bone">Drop a folder</dt><dd className="text-ash">Open a saved world</dd>
      </dl>
      <h2 className="mt-5 font-semibold">Accuracy</h2>
      <p className="mt-1 text-[13px] text-ash">Saved worlds are only read, never changed, so it's safe to open one while the game or server is running; use Reload to see new chunks. Biomes match the game exactly. Structure markers use biome checks, so on rare occasions a marker shows a structure that failed to generate because of terrain. Spawn is an estimate.</p>
      <h2 className="mt-5 font-semibold">Credits</h2>
      <p className="mt-1 text-[13px] text-ash">
        World generation by cubiomes, © 2020 Cubitect, through xpple's fork, which adds 1.21.5 to 26.4. The fork includes ScriptLine's loot library and cJSON by Dave Gamble. All are used under the MIT License. Minecraft is a trademark of Mojang Synergies AB; SeedMap is not affiliated with Mojang or Microsoft.
      </p>
      </div>
    </div>
  );
}
