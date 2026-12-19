import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Info, Layers, Search } from "lucide-react";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api, type BiomeInfo, type Dim, type StructureKind, type StructureTypeInfo, type VersionInfo, type World } from "./lib/api";
import { load, loadArray, save } from "./lib/persist";
import { MapView, type LayerStatus, type MapHandle } from "./components/MapView";
import { WorldPanel } from "./components/WorldPanel";
import { SearchPanel } from "./components/SearchPanel";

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
  layers: ["village", "outpost", "mansion", "monument", "ancient_city", "abandoned_camp", "desert_pyramid", "jungle_temple", "swamp_hut", "igloo", "fortress", "bastion", "end_city"],
  slime: false,
  strongholds: true,
  spawn: true,
};

/** v2: world generation now reaches 26.x, so saved settings move to the newest version once. */
const SCHEMA = 2;

const Y_LEVEL: Record<YMode, number> = { surface: 320, sea: 63, deep: -40 };

type Tab = "world" | "search" | "about";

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
  const mapRef = useRef<MapHandle>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 3200);
  }, []);

  const update = useCallback((patch: Partial<Settings>) => setSettings((s) => ({ ...s, ...patch })), []);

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
    </button>
  );

  const ready = !!settings.seed && !!settings.mc;

  return (
    <div className="flex h-full">
      <nav className="flex w-[60px] flex-none flex-col items-center gap-1.5 border-r border-stone bg-deepslate py-3" aria-label="Panels">
        <img src="/app-icon.png" alt="" className="mb-3 h-8 w-8" />
        {railButton("world", "Map", Layers)}
        {railButton("search", "Find seeds", Search)}
        <div className="flex-1" />
        {railButton("about", "About", Info)}
      </nav>

      {tab && (
        <aside className="panel-scroll w-[340px] flex-none overflow-y-auto border-r border-stone bg-deepslate">
          {tab === "world" && (
            <WorldPanel
              settings={settings}
              update={update}
              versions={versions}
              structureTypes={structureTypes}
              status={status}
              recent={recent}
              applySeedText={applySeedText}
              randomSeed={randomSeed}
              exportView={exportView}
              exporting={exporting}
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
          {tab === "about" && <About />}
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
            onStatus={setStatus}
            onNotify={notify}
          />
        ) : (
          <div className="grid h-full place-items-center text-ash">Loading world generator…</div>
        )}
        {toast && (
          <div role="status" className="absolute left-1/2 top-4 z-[600] -translate-x-1/2 rounded-[10px] border border-stone bg-deepslate px-4 py-2 text-sm shadow-xl shadow-black/40">
            {toast}
          </div>
        )}
      </main>
    </div>
  );
}

function About() {
  return (
    <div className="px-5 py-5 text-[14px] leading-relaxed">
      <h1 className="text-[26px] font-bold leading-tight">SeedMap</h1>
      <p className="mt-2 text-ash">Biomes and structures for every Minecraft Java Edition seed, from Beta 1.7 to 26.4. Everything is generated on this computer.</p>
      <h2 className="mt-5 font-semibold">Shortcuts</h2>
      <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 text-[13px]">
        <dt className="tnum text-bone">Ctrl L</dt><dd className="text-ash">Edit the seed</dd>
        <dt className="tnum text-bone">Ctrl F</dt><dd className="text-ash">Find seeds</dd>
        <dt className="tnum text-bone">+ and −</dt><dd className="text-ash">Zoom the map</dd>
        <dt className="tnum text-bone">Arrow keys</dt><dd className="text-ash">Pan the map</dd>
      </dl>
      <h2 className="mt-5 font-semibold">Accuracy</h2>
      <p className="mt-1 text-[13px] text-ash">Biomes match the game exactly. Structure markers use biome checks, so on rare occasions a marker shows a structure that failed to generate because of terrain. Spawn is an estimate.</p>
      <h2 className="mt-5 font-semibold">Credits</h2>
      <p className="mt-1 text-[13px] text-ash">
        World generation by cubiomes, © 2020 Cubitect, through xpple's fork, which adds 1.21.5 to 26.4. The fork includes ScriptLine's loot library and cJSON by Dave Gamble. All are used under the MIT License. Minecraft is a trademark of Mojang Synergies AB; SeedMap is not affiliated with Mojang or Microsoft.
      </p>
    </div>
  );
}
