import { forwardRef, useEffect, useImperativeHandle, useRef, useState } from "react";
import L from "leaflet";
import { Crosshair, Minus, Plus } from "lucide-react";
import {
  api, biomeTileUrl, exploredTileUrl, fmt, playerName, slimeTileUrl, terrainTileUrl,
  type BiomeInfo, type Rect, type StructureKind, type StructureTypeInfo, type World, type WorldInfo,
} from "../lib/api";
import { markerHtml, type MarkerKind } from "../lib/structures";

export interface MapHandle {
  goTo(x: number, z: number, zoom?: number): void;
  rect(): Rect;
  center(): { x: number; z: number };
}

export type LayerStatus = Partial<Record<StructureKind, "shown" | "zoom">>;

/** An opened save: its own layers, and whether the map shows its seed. */
export interface SavedLayers {
  id: number;
  info: WorldInfo;
  matches: boolean;
}

interface Props {
  world: World;
  y: number;
  shading: boolean;
  layers: StructureKind[];
  structureTypes: StructureTypeInfo[];
  biomes: BiomeInfo[];
  showSlime: boolean;
  showStrongholds: boolean;
  showSpawn: boolean;
  saved: SavedLayers | null;
  showTerrain: boolean;
  showExplored: boolean;
  showPlayers: boolean;
  onStatus(status: LayerStatus): void;
  onNotify(msg: string): void;
}

/** One map unit = one block. Leaflet lat grows north, Minecraft Z grows south. */
const toLatLng = (x: number, z: number) => L.latLng(-z, x);

/** Above this many regions in view a structure type is hidden ("zoom in"). */
const CLIENT_REGION_LIMIT = 2500;
const SLIME_MIN_ZOOM = -3;

export const MapView = forwardRef<MapHandle, Props>(function MapView(props, ref) {
  const el = useRef<HTMLDivElement>(null);
  const map = useRef<L.Map | null>(null);
  const biomeLayer = useRef<L.TileLayer | null>(null);
  const slimeLayer = useRef<L.TileLayer | null>(null);
  const structLayer = useRef<L.LayerGroup | null>(null);
  const specialLayer = useRef<L.LayerGroup | null>(null);
  const terrainLayer = useRef<L.TileLayer | null>(null);
  const exploredLayer = useRef<L.TileLayer | null>(null);
  const playerLayer = useRef<L.LayerGroup | null>(null);
  const markers = useRef(new Map<string, L.Marker>());
  const fetchSeq = useRef(0);
  const propsRef = useRef(props);
  propsRef.current = props;

  const [cursor, setCursor] = useState<{ x: number; z: number } | null>(null);
  const [biome, setBiome] = useState<{ id: number; name: string } | null>(null);
  const [zoom, setZoom] = useState(-2);
  const [goto, setGoto] = useState("");

  useImperativeHandle(ref, () => ({
    goTo(x, z, zoomLevel) {
      map.current?.setView(toLatLng(x, z), zoomLevel ?? map.current.getZoom());
    },
    rect: () => viewRect(0),
    center() {
      const c = map.current!.getCenter();
      return { x: Math.round(c.lng), z: Math.round(-c.lat) };
    },
  }));

  function viewRect(pad: number): Rect {
    const b = map.current!.getBounds().pad(pad);
    return {
      x0: Math.floor(b.getWest()),
      x1: Math.ceil(b.getEast()),
      z0: Math.floor(-b.getNorth()),
      z1: Math.ceil(-b.getSouth()),
    };
  }

  // ---------- init ----------
  useEffect(() => {
    const m = L.map(el.current!, {
      crs: L.CRS.Simple,
      minZoom: -8,
      maxZoom: 4,
      zoomControl: false,
      attributionControl: false,
      zoomSnap: 1,
      wheelPxPerZoomLevel: 90,
      keyboard: true,
    }).setView([0, 0], -2);
    map.current = m;
    const p = propsRef.current;
    biomeLayer.current = L.tileLayer(biomeTileUrl(p.world, p.y, p.shading), {
      tileSize: 256, minZoom: -8, maxZoom: 4, minNativeZoom: -8, maxNativeZoom: 0,
      noWrap: true, keepBuffer: 3, updateWhenZooming: false,
    }).addTo(m);
    slimeLayer.current = L.tileLayer(slimeTileUrl(p.world), {
      tileSize: 256, minZoom: SLIME_MIN_ZOOM, maxZoom: 4, minNativeZoom: SLIME_MIN_ZOOM, maxNativeZoom: 0,
      noWrap: true, updateWhenZooming: false, zIndex: 5,
    });
    structLayer.current = L.layerGroup().addTo(m);
    specialLayer.current = L.layerGroup().addTo(m);
    playerLayer.current = L.layerGroup().addTo(m);

    let timer: number | undefined;
    const schedule = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(refreshStructures, 120);
    };
    m.on("moveend zoomend", schedule);
    m.on("zoomend", () => setZoom(m.getZoom()));

    // Cursor readout: show coordinates instantly, biome with latest-wins requests.
    let inFlight = false;
    let pending: { x: number; z: number } | null = null;
    const lookup = () => {
      if (inFlight || !pending) return;
      const q = pending;
      pending = null;
      inFlight = true;
      const cur = propsRef.current;
      api.biomeAt(cur.world, q.x, q.z, cur.y)
        .then(setBiome)
        .catch(() => setBiome(null))
        .finally(() => {
          inFlight = false;
          lookup();
        });
    };
    m.on("mousemove", (e: L.LeafletMouseEvent) => {
      const c = { x: Math.floor(e.latlng.lng), z: Math.floor(-e.latlng.lat) };
      setCursor(c);
      pending = c;
      lookup();
    });
    m.on("mouseout", () => setCursor(null));

    return () => {
      window.clearTimeout(timer);
      m.remove();
      map.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // ---------- tile layers follow world settings ----------
  const { world, y, shading, showSlime, showStrongholds, showSpawn, layers, structureTypes, saved, showTerrain, showExplored, showPlayers } = props;
  const worldKey = `${world.mc}/${world.largeBiomes}/${world.dim}/${world.seed}`;

  useEffect(() => {
    biomeLayer.current?.setUrl(biomeTileUrl(world, y, shading));
  }, [worldKey, y, shading]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const m = map.current;
    const sl = slimeLayer.current;
    if (!m || !sl) return;
    sl.setUrl(slimeTileUrl(world));
    const want = showSlime && world.dim === "overworld";
    if (want && !m.hasLayer(sl)) sl.addTo(m);
    if (!want && m.hasLayer(sl)) sl.remove();
  }, [worldKey, showSlime]); // eslint-disable-line react-hooks/exhaustive-deps

  // Saved-world layers: real terrain over the generated map, then fog.
  const savedId = saved?.id ?? 0;
  const terrainOk = !!saved?.info.terrainSupported;
  useEffect(() => {
    const m = map.current;
    if (!m) return;
    const sync = (ref: React.MutableRefObject<L.TileLayer | null>, want: boolean, url: () => string, zIndex: number) => {
      ref.current?.remove();
      ref.current = null;
      if (!want) return;
      ref.current = L.tileLayer(url(), {
        tileSize: 256, minZoom: -8, maxZoom: 4, minNativeZoom: -8, maxNativeZoom: 0,
        noWrap: true, keepBuffer: 2, updateWhenZooming: false, zIndex,
      }).addTo(m);
    };
    sync(terrainLayer, !!savedId && showTerrain && terrainOk, () => terrainTileUrl(savedId, world.dim), 2);
    sync(exploredLayer, !!savedId && showExplored, () => exploredTileUrl(savedId, world.dim), 3);
  }, [savedId, world.dim, showTerrain, showExplored, terrainOk]);

  useEffect(() => {
    const group = playerLayer.current;
    if (!group) return;
    group.clearLayers();
    if (!saved || !showPlayers) return;
    for (const pl of saved.info.players) {
      const name = playerName(pl);
      if (pl.death?.dim === world.dim) group.addLayer(makeMarker("death", `Where ${name} last died`, pl.death.x, pl.death.z, 1050));
      if (pl.respawn?.dim === world.dim) group.addLayer(makeMarker("bed", `${name}'s respawn point`, pl.respawn.x, pl.respawn.z, 1060));
      if (pl.pos?.dim === world.dim) group.addLayer(makeMarker("player", name, pl.pos.x, pl.pos.z, 1100));
    }
  }, [savedId, world.dim, showPlayers]); // eslint-disable-line react-hooks/exhaustive-deps

  // World change invalidates every marker.
  useEffect(() => {
    structLayer.current?.clearLayers();
    markers.current.clear();
  }, [worldKey]);

  useEffect(() => {
    refreshStructures();
  }, [worldKey, layers.join(","), structureTypes]); // eslint-disable-line react-hooks/exhaustive-deps

  // Spawn + strongholds (Overworld only).
  useEffect(() => {
    const group = specialLayer.current;
    if (!group) return;
    group.clearLayers();
    if (world.dim !== "overworld") return;
    let alive = true;
    const w = world;
    const savedSpawn = saved?.matches ? saved.info.spawn : null;
    if (showSpawn && savedSpawn) {
      group.addLayer(makeMarker("spawn", "World spawn", savedSpawn[0], savedSpawn[2], 1000));
    } else if (showSpawn) {
      api.spawn(w, false).then(([x, z]) => {
        if (alive) group.addLayer(makeMarker("spawn", "World spawn (estimate)", x, z, 1000));
      }).catch((e) => props.onNotify(`Couldn't find spawn: ${e}`));
    }
    if (showStrongholds) {
      api.strongholds(w).then((list) => {
        if (!alive) return;
        list.forEach(([x, z], i) => group.addLayer(makeMarker("stronghold", `Stronghold ${i + 1}`, x, z, 900)));
      }).catch((e) => props.onNotify(`Couldn't find strongholds: ${e}`));
    }
    return () => {
      alive = false;
    };
  }, [worldKey, showSpawn, showStrongholds, savedId, saved?.matches]); // eslint-disable-line react-hooks/exhaustive-deps

  function makeMarker(kind: MarkerKind, title: string, x: number, z: number, zOffset = 0) {
    const icon = L.divIcon({ html: markerHtml(kind), className: "", iconSize: [22, 22], iconAnchor: [11, 11] });
    const mk = L.marker(toLatLng(x + 0.5, z + 0.5), { icon, title, zIndexOffset: zOffset, keyboard: false });
    mk.bindPopup(() => popupContent(title, x, z), { closeButton: false, offset: [0, -6] });
    return mk;
  }

  function popupContent(title: string, x: number, z: number) {
    const dim = propsRef.current.world.dim;
    const root = document.createElement("div");
    root.className = "flex flex-col gap-1.5 min-w-40";
    const h = document.createElement("div");
    h.className = "font-semibold text-[14px]";
    h.textContent = title;
    const c = document.createElement("div");
    c.className = "tnum text-ash";
    c.textContent = `X ${fmt.format(x)}   Z ${fmt.format(z)}`;
    root.append(h, c);
    if (dim === "nether") {
      const ow = document.createElement("div");
      ow.className = "tnum text-ash text-[12px]";
      ow.textContent = `Overworld X ${fmt.format(x * 8)}   Z ${fmt.format(z * 8)}`;
      root.append(ow);
    }
    const b = document.createElement("button");
    b.className = "btn mt-1 text-[12px] py-1";
    b.textContent = "Copy /tp command";
    b.onclick = () => {
      navigator.clipboard.writeText(`/tp @s ${x} ~ ${z}`).then(
        () => (b.textContent = "Copied"),
        () => (b.textContent = "Copy failed"),
      );
    };
    root.append(b);
    return root;
  }

  function refreshStructures() {
    const m = map.current;
    const group = structLayer.current;
    if (!m || !group) return;
    const p = propsRef.current;
    const rect = viewRect(0.15);
    const status: LayerStatus = {};
    const ask: StructureKind[] = [];
    for (const t of p.structureTypes) {
      if (t.dim !== p.world.dim || !p.layers.includes(t.kind)) continue;
      const regions = ((rect.x1 - rect.x0) / t.regionBlocks + 1) * ((rect.z1 - rect.z0) / t.regionBlocks + 1);
      if (regions > CLIENT_REGION_LIMIT) status[t.kind] = "zoom";
      else ask.push(t.kind);
    }
    const seq = ++fetchSeq.current;
    const apply = (hits: { kind: StructureKind; x: number; z: number }[]) => {
      const next = new Map<string, L.Marker>();
      const names = new Map(p.structureTypes.map((t) => [t.kind, t.name]));
      for (const h of hits) {
        const key = `${h.kind}:${h.x}:${h.z}`;
        let mk = markers.current.get(key);
        if (!mk) {
          mk = makeMarker(h.kind, names.get(h.kind) ?? h.kind, h.x, h.z);
          group.addLayer(mk);
        }
        next.set(key, mk);
      }
      for (const [key, mk] of markers.current) if (!next.has(key)) group.removeLayer(mk);
      markers.current = next;
    };
    if (ask.length === 0) {
      apply([]);
      p.onStatus(status);
      return;
    }
    api.structures(p.world, rect, ask)
      .then((res) => {
        if (seq !== fetchSeq.current) return;
        const hits: { kind: StructureKind; x: number; z: number }[] = [];
        for (const r of res) {
          status[r.kind] = r.tooMany ? "zoom" : "shown";
          for (const [x, z] of r.hits) hits.push({ kind: r.kind, x, z });
        }
        apply(hits);
        p.onStatus(status);
      })
      .catch((e) => p.onNotify(`Couldn't load structures: ${e}`));
  }

  function submitGoto(e: React.FormEvent) {
    e.preventDefault();
    const nums = goto.match(/-?\d+/g)?.map(Number);
    if (!nums || nums.length < 2) {
      props.onNotify("Enter coordinates as X Z, for example 1200 -340");
      return;
    }
    // Accept "x y z" from F3 copy as well as "x z".
    const [x, z] = nums.length >= 3 ? [nums[0], nums[2]] : [nums[0], nums[1]];
    map.current?.setView(toLatLng(x, z), Math.max(map.current.getZoom(), -2));
  }

  const biomeColor = biome ? props.biomes.find((b) => b.id === biome.id)?.color : undefined;
  const bpp = Math.pow(2, -zoom);

  return (
    <div className="relative h-full w-full">
      <div ref={el} className="absolute inset-0" />

      {/* Go to + zoom */}
      <div className="absolute right-4 top-4 z-[500] flex items-start gap-2">
        <form onSubmit={submitGoto} className="flex items-center gap-1.5 rounded-[10px] border border-stone bg-deepslate/95 p-1 pl-2.5 shadow-lg shadow-black/30 backdrop-blur">
          <Crosshair size={15} className="text-ash" aria-hidden />
          <input
            className="w-36 bg-transparent py-1 text-sm outline-none placeholder:text-ash/70"
            placeholder="Go to X Z"
            aria-label="Go to coordinates"
            value={goto}
            onChange={(e) => setGoto(e.target.value)}
          />
          <button type="submit" className="btn py-1 text-sm">Go</button>
        </form>
        <div className="flex flex-col overflow-hidden rounded-[10px] border border-stone bg-deepslate/95 shadow-lg shadow-black/30">
          <button className="grid h-9 w-9 place-items-center hover:bg-stone" aria-label="Zoom in" onClick={() => map.current?.zoomIn()}>
            <Plus size={16} />
          </button>
          <div className="h-px bg-stone" />
          <button className="grid h-9 w-9 place-items-center hover:bg-stone" aria-label="Zoom out" onClick={() => map.current?.zoomOut()}>
            <Minus size={16} />
          </button>
        </div>
      </div>

      {/* Cursor readout */}
      <div className="pointer-events-none absolute bottom-4 left-4 z-[500] flex items-center gap-3 rounded-[10px] border border-stone bg-deepslate/95 px-3 py-2 text-sm shadow-lg shadow-black/30">
        {cursor ? (
          <>
            <span className="tnum"><span className="text-ash">X</span> {fmt.format(cursor.x)}</span>
            <span className="tnum"><span className="text-ash">Z</span> {fmt.format(cursor.z)}</span>
            {props.world.dim === "nether" && (
              <span className="tnum text-ash">Overworld {fmt.format(cursor.x * 8)}, {fmt.format(cursor.z * 8)}</span>
            )}
            {biome && (
              <span className="flex items-center gap-1.5 border-l border-stone pl-3">
                <span
                  className="h-3 w-3 rounded-[3px] ring-1 ring-black/40"
                  style={{ background: biomeColor ? `rgb(${biomeColor.join(",")})` : "transparent" }}
                />
                {biome.name}
              </span>
            )}
          </>
        ) : (
          <span className="text-ash">Point at the map to read coordinates</span>
        )}
      </div>
      <div className="pointer-events-none absolute bottom-4 right-4 z-[500] rounded-md bg-deepslate/80 px-2 py-1 text-xs text-ash tnum">
        {bpp >= 1 ? `1 pixel = ${fmt.format(bpp)} block${bpp === 1 ? "" : "s"}` : `1 block = ${fmt.format(1 / bpp)} pixels`}
        {props.showSlime && props.world.dim === "overworld" && zoom < SLIME_MIN_ZOOM && "  Zoom in for slime chunks"}
      </div>
    </div>
  );
});

