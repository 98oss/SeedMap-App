import { forwardRef, useEffect, useImperativeHandle, useRef, useState } from "react";
import L from "leaflet";
import { Box, Copy, Crosshair, Flag, Home, MapPin, Minus, Plus, Square, SquareCheckBig, Undo2, X } from "lucide-react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  api, biomeTileUrl, exploredTileUrl, fmt, playerName, slimeTileUrl, terrainTileUrl,
  type BiomeInfo, type EndGateway, type Rect, type StructureKind, type StructureTypeInfo, type World, type WorldInfo,
} from "../lib/api";
import { markerHtml, type MarkerKind } from "../lib/structures";
import { loadValue, save } from "../lib/persist";
import { BRUSHES, SearchedAreas, searchedLayer, type Brush } from "../lib/searched";
import { Segmented } from "./controls";
import { tpCommand, type Waypoint } from "../lib/waypoints";

export interface MapHandle {
  goTo(x: number, z: number, zoom?: number): void;
  /** Drop the pin on block (x, z) and center the map on it. */
  pinAt(x: number, z: number): void;
  /** Turn on the tool for ticking off searched chunks. */
  startMarking(): void;
  /** The pinned block, if there is a pin. */
  pinned(): { x: number; z: number } | null;
  rect(): Rect;
  center(): { x: number; z: number };
  zoom(): number;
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
  /** End: the 20 main-island gateways and the outer gateways they lead to. */
  showGateways: boolean;
  saved: SavedLayers | null;
  showTerrain: boolean;
  showExplored: boolean;
  showPlayers: boolean;
  showSearched: boolean;
  /** Hide End Cities that have no ship. */
  endShipsOnly: boolean;
  waypoints: Waypoint[];
  showWaypoints: boolean;
  onAddWaypoint(x: number, z: number): void;
  onEditWaypoint(id: string): void;
  /** Jump to the home waypoint, switching dimension if needed. */
  onGoHome(): void;
  /** Open the 3D view on block (x, z); undefined where there's no 3D view (the Nether). */
  onView3D?: (x: number, z: number) => void;
  onStatus(status: LayerStatus): void;
  onNotify(msg: string): void;
}

/** One map unit = one block. Leaflet lat grows north, Minecraft Z grows south. */
const toLatLng = (x: number, z: number) => L.latLng(-z, x);

/** Above this many regions in view a structure type is hidden ("zoom in"). */
const CLIENT_REGION_LIMIT = 2500;
/** Buried treasure uses a one-chunk grid; the backend rules most chunks out cheaply. */
const CLIENT_CHUNK_LIMIT = 300_000;
const SLIME_MIN_ZOOM = -3;

/** Zoom Go to uses at least, so the pinned block is easy to see. */
const PIN_MIN_ZOOM = -1;

type Block = { x: number; z: number };
/** One chunk's state before a stroke changed it, so the stroke can be undone. */
type Change = { cx: number; cz: number; was: boolean };
const UNDO_LIMIT = 100;

function loadSearched(key: string) {
  try {
    return SearchedAreas.parse(JSON.parse(localStorage.getItem(`seedmap:${key}`) ?? "null"));
  } catch {
    return new SearchedAreas();
  }
}
const blockAt = (ll: L.LatLng): Block => ({ x: Math.floor(ll.lng), z: Math.floor(-ll.lat) });

/** A teardrop whose tip sits on the block, so it reads differently from the round markers. */
const PIN_ICON = L.divIcon({
  className: "",
  html: `<div class="sm-pin"><svg width="26" height="34" viewBox="0 0 26 34" aria-hidden="true"><path d="M13 1.5C6.6 1.5 1.5 6.5 1.5 12.8 1.5 21.3 13 32.5 13 32.5S24.5 21.3 24.5 12.8C24.5 6.5 19.4 1.5 13 1.5Z" fill="#4a6cf0" stroke="#e7e2d6" stroke-width="2"/><circle cx="13" cy="12.6" r="4.2" fill="#e7e2d6"/></svg></div>`,
  iconSize: [26, 34],
  iconAnchor: [13, 33],
  popupAnchor: [0, -30],
});

const HOME_SVG = renderToStaticMarkup(<Home size={13} strokeWidth={2.6} />);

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
  const waypointLayer = useRef<L.LayerGroup | null>(null);
  const markers = useRef(new Map<string, L.Marker>());
  const pinMarker = useRef<L.Marker | null>(null);
  const pinBlock = useRef<L.Rectangle | null>(null);
  const fetchSeq = useRef(0);
  const propsRef = useRef(props);
  propsRef.current = props;

  const [cursor, setCursor] = useState<{ x: number; z: number } | null>(null);
  const [biome, setBiome] = useState<{ id: number; name: string } | null>(null);
  const [zoom, setZoom] = useState(-2);
  const [goto, setGoto] = useState("");
  const [pin, setPin] = useState<Block | null>(null);
  const [pinBiome, setPinBiome] = useState<{ id: number; name: string } | null>(null);
  const pinRef = useRef(pin);
  pinRef.current = pin;
  // Where you were and your pin are remembered for each seed and dimension.
  const placeKey = `${props.world.seed}/${props.world.dim}`;
  const placeKeyRef = useRef(placeKey);
  placeKeyRef.current = placeKey;
  /** Changes the pin and remembers it for this seed and dimension. */
  function setPinSaved(b: Block | null) {
    setPin(b);
    save(`pin:${placeKeyRef.current}`, b);
  }

  // Searched areas: chunks the player has ticked off, saved per seed and dimension.
  const searched = useRef(new SearchedAreas());
  const searchedTiles = useRef<ReturnType<typeof searchedLayer> | null>(null);
  const undoStack = useRef<Change[][]>([]);
  const [searchedCount, setSearchedCount] = useState(0);
  const [undoCount, setUndoCount] = useState(0);
  const [marking, setMarking] = useState(false);
  const [brush, setBrush] = useState<Brush>(() => {
    const b = localStorage.getItem("seedmap:markBrush");
    return b && b in BRUSHES ? (b as Brush) : "chunk";
  });
  const [erasing, setErasing] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const markRef = useRef({ marking, brush, erasing });
  markRef.current = { marking, brush, erasing };
  const searchedKey = `searched:${props.world.seed}:${props.world.dim}`;
  const searchedKeyRef = useRef(searchedKey);
  searchedKeyRef.current = searchedKey;

  useImperativeHandle(ref, () => ({
    goTo(x, z, zoomLevel) {
      map.current?.setView(toLatLng(x, z), zoomLevel ?? map.current.getZoom());
    },
    pinAt: dropPinAndCenter,
    startMarking: () => setMarking(true),
    pinned: () => pinRef.current,
    rect: () => viewRect(0),
    center() {
      const c = map.current!.getCenter();
      return { x: Math.round(c.lng), z: Math.round(-c.lat) };
    },
    zoom: () => map.current?.getZoom() ?? -2,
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
    waypointLayer.current = L.layerGroup().addTo(m);
    searchedTiles.current = searchedLayer(() => searched.current);

    let timer: number | undefined;
    const schedule = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(refreshStructures, 120);
    };
    m.on("moveend zoomend", schedule);
    // Remember the view a moment after it settles.
    let saveTimer: number | undefined;
    m.on("moveend zoomend", () => {
      window.clearTimeout(saveTimer);
      saveTimer = window.setTimeout(() => {
        const c = m.getCenter();
        save(`view:${placeKeyRef.current}`, { x: Math.round(c.lng), z: Math.round(-c.lat), zoom: m.getZoom() });
      }, 400);
    });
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

    // Clicking the map drops the pin there, unless the click is only closing a popup.
    let popupOpen = false;
    let closingPopup = false;
    m.on("popupopen", () => (popupOpen = true));
    m.on("popupclose", () => (popupOpen = false));
    m.on("mousedown", () => (closingPopup = popupOpen));
    m.on("click", (e: L.LeafletMouseEvent) => {
      if (markRef.current.marking) return;
      if (closingPopup) {
        closingPopup = false;
        return;
      }
      const b = blockAt(e.latlng);
      setPinSaved(b);
      setGoto(`${b.x} ${b.z}`);
    });

    // Right-click: a small menu for the block under the cursor.
    m.on("contextmenu", (e: L.LeafletMouseEvent) => {
      if (markRef.current.marking) return;
      const b = blockAt(e.latlng);
      const action = (label: string, run: () => void, primary = false) => {
        const btn = document.createElement("button");
        btn.className = `btn text-[12px] py-1 ${primary ? "btn-primary" : ""}`;
        btn.textContent = label;
        btn.onclick = () => {
          m.closePopup();
          run();
        };
        return btn;
      };
      const content = popupContent("This spot", b.x, b.z, [
        action("Add waypoint here", () => propsRef.current.onAddWaypoint(b.x, b.z), true),
        action("Drop pin here", () => {
          setPinSaved(b);
          setGoto(`${b.x} ${b.z}`);
        }),
        ...(propsRef.current.onView3D ? [action("View in 3D", () => propsRef.current.onView3D?.(b.x, b.z))] : []),
      ], null, true);
      L.popup({ closeButton: false, offset: [0, -2] }).setLatLng(toLatLng(b.x + 0.5, b.z + 0.5)).setContent(content).openOn(m);
    });

    return () => {
      window.clearTimeout(timer);
      m.remove();
      map.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // ---------- back to where you were in this seed and dimension ----------
  useEffect(() => {
    const m = map.current;
    if (!m) return;
    const v = loadValue<{ x: number; z: number; zoom: number } | null>(`view:${placeKey}`, null);
    if (v && Number.isFinite(v.x) && Number.isFinite(v.z)) m.setView(toLatLng(v.x, v.z), Number.isFinite(v.zoom) ? v.zoom : m.getZoom());
    const p = loadValue<Block | null>(`pin:${placeKey}`, null);
    const ok = p && Number.isFinite(p.x) && Number.isFinite(p.z);
    setPin(ok ? { x: p.x, z: p.z } : null);
    setGoto(ok ? `${p.x} ${p.z}` : "");
  }, [placeKey]);

  // ---------- tile layers follow world settings ----------
  const { world, y, shading, showSlime, showStrongholds, showSpawn, layers, structureTypes, saved, showTerrain, showExplored, showPlayers, showWaypoints } = props;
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

  // ---------- waypoints ----------
  const wpSig = props.waypoints.map((w) => `${w.id}|${w.name}|${w.dim}|${w.x}|${w.y}|${w.z}|${w.color}|${w.visible}|${w.home}`).join(";");
  const home = props.waypoints.find((w) => w.home) ?? null;
  useEffect(() => {
    const group = waypointLayer.current;
    if (!group) return;
    group.clearLayers();
    if (!showWaypoints) return;
    for (const w of props.waypoints) {
      if (w.dim !== world.dim || !w.visible) continue;
      const el = document.createElement("div");
      el.className = w.home ? "sm-wp-home" : "sm-wp";
      el.style.setProperty("--c", w.color);
      if (w.home) el.innerHTML = HOME_SVG;
      const label = document.createElement("span");
      label.className = "sm-wp-label";
      label.textContent = w.name;
      el.append(label);
      const size = w.home ? 22 : 16;
      const icon = L.divIcon({ html: el, className: "", iconSize: [size, size], iconAnchor: [size / 2, size / 2] });
      const mk = L.marker(toLatLng(w.x + 0.5, w.z + 0.5), { icon, title: w.name, zIndexOffset: w.home ? 1600 : 1500, keyboard: false });
      mk.bindPopup(() => {
        const edit = document.createElement("button");
        edit.className = "btn text-[12px] py-1";
        edit.textContent = "Edit waypoint";
        edit.onclick = () => {
          mk.closePopup();
          propsRef.current.onEditWaypoint(w.id);
        };
        return popupContent(w.name, w.x, w.z, [edit], w.y);
      }, { closeButton: false, offset: [0, -4] });
      group.addLayer(mk);
    }
  }, [wpSig, world.dim, showWaypoints]); // eslint-disable-line react-hooks/exhaustive-deps

  // ---------- pin ----------
  useEffect(() => {
    const m = map.current;
    if (!m) return;
    if (!pin) {
      pinMarker.current?.remove();
      pinBlock.current?.remove();
      pinMarker.current = null;
      pinBlock.current = null;
      return;
    }
    const tip = toLatLng(pin.x + 0.5, pin.z + 0.5);
    const cell = L.latLngBounds(toLatLng(pin.x, pin.z), toLatLng(pin.x + 1, pin.z + 1));
    if (!pinMarker.current) {
      // Outline of the exact block; too small to see until you zoom in.
      pinBlock.current = L.rectangle(cell, {
        color: "#e7e2d6", weight: 1.5, fill: true, fillColor: "#4a6cf0", fillOpacity: 0.35, interactive: false,
      }).addTo(m);
      const mk = L.marker(tip, { icon: PIN_ICON, draggable: true, autoPan: true, zIndexOffset: 2000, keyboard: false, title: "Pinned spot. Drag to move." });
      mk.on("dragend", () => {
        const b = blockAt(mk.getLatLng());
        setPinSaved(b);
        setGoto(`${b.x} ${b.z}`);
      });
      mk.bindPopup(() => {
        const cur = pinRef.current ?? pin;
        const remove = document.createElement("button");
        remove.className = "btn text-[12px] py-1";
        remove.textContent = "Remove pin";
        remove.onclick = () => setPinSaved(null);
        return popupContent("Pinned spot", cur.x, cur.z, [remove]);
      }, { closeButton: false });
      pinMarker.current = mk.addTo(m);
    } else {
      pinMarker.current.setLatLng(tip);
      pinBlock.current?.setBounds(cell);
    }
  }, [pin?.x, pin?.z]); // eslint-disable-line react-hooks/exhaustive-deps

  // Biome under the pin, for the current world and layer.
  useEffect(() => {
    if (!pin) {
      setPinBiome(null);
      return;
    }
    let alive = true;
    api.biomeAt(world, pin.x, pin.z, y)
      .then((b) => alive && setPinBiome(b))
      .catch(() => alive && setPinBiome(null));
    return () => {
      alive = false;
    };
  }, [pin?.x, pin?.z, worldKey, y]); // eslint-disable-line react-hooks/exhaustive-deps

  // ---------- searched areas ----------
  useEffect(() => {
    searched.current = loadSearched(searchedKey);
    undoStack.current = [];
    setUndoCount(0);
    setSearchedCount(searched.current.count);
    setConfirmClear(false);
    searchedTiles.current?.refresh();
  }, [searchedKey]);

  useEffect(() => {
    const m = map.current;
    const layer = searchedTiles.current?.layer;
    if (!m || !layer) return;
    const want = props.showSearched || marking;
    if (want && !m.hasLayer(layer)) layer.addTo(m);
    if (!want && m.hasLayer(layer)) layer.remove();
  }, [props.showSearched, marking]);

  useEffect(() => localStorage.setItem("seedmap:markBrush", brush), [brush]);

  /** Set chunks on or off, recording what changed. Returns the changes. */
  function applyChunks(cx0: number, cz0: number, cx1: number, cz1: number, on: boolean, into: Change[]) {
    const s = searched.current;
    for (let cz = cz0; cz < cz1; cz++) for (let cx = cx0; cx < cx1; cx++) if (s.set(cx, cz, on)) into.push({ cx, cz, was: !on });
    searchedTiles.current?.refresh({ x0: cx0 * 16, z0: cz0 * 16, x1: cx1 * 16, z1: cz1 * 16 });
    setSearchedCount(s.count);
  }

  function commit(changes: Change[]) {
    if (changes.length === 0) return;
    undoStack.current.push(changes);
    if (undoStack.current.length > UNDO_LIMIT) undoStack.current.shift();
    setUndoCount(undoStack.current.length);
    save(searchedKeyRef.current, searched.current.serialize());
  }

  function undo() {
    const changes = undoStack.current.pop();
    if (!changes) return;
    const s = searched.current;
    let x0 = Infinity, z0 = Infinity, x1 = -Infinity, z1 = -Infinity;
    for (const c of changes) {
      s.set(c.cx, c.cz, c.was);
      x0 = Math.min(x0, c.cx); z0 = Math.min(z0, c.cz); x1 = Math.max(x1, c.cx + 1); z1 = Math.max(z1, c.cz + 1);
    }
    searchedTiles.current?.refresh({ x0: x0 * 16, z0: z0 * 16, x1: x1 * 16, z1: z1 * 16 });
    setSearchedCount(s.count);
    setUndoCount(undoStack.current.length);
    save(searchedKeyRef.current, s.serialize());
  }

  function clearSearched() {
    const changes: Change[] = [];
    for (const [cx, cz] of searched.current.all()) {
      searched.current.set(cx, cz, false);
      changes.push({ cx, cz, was: true });
    }
    searchedTiles.current?.refresh();
    setSearchedCount(0);
    setConfirmClear(false);
    commit(changes);
    props.onNotify(`Cleared ${fmt.format(changes.length)} searched chunk${changes.length === 1 ? "" : "s"}. Undo brings them back.`);
  }

  function toggleChunk(cx: number, cz: number) {
    const changes: Change[] = [];
    applyChunks(cx, cz, cx + 1, cz + 1, !searched.current.has(cx, cz), changes);
    commit(changes);
  }

  // Mark mode: drag paints cells, right-drag or Erase removes them, Space pans.
  useEffect(() => {
    const m = map.current;
    if (!m || !marking) return;
    const box = m.getContainer();
    m.closePopup();
    m.dragging.disable();
    box.classList.add("sm-marking");

    let stroke: Change[] | null = null;
    let on = true;
    let last: Block | null = null;
    let panning = false;
    const done = new Set<string>();
    let hover: L.Rectangle | null = null;

    const cellOf = (b: Block) => {
      const size = BRUSHES[markRef.current.brush].blocks;
      return { x: Math.floor(b.x / size) * size, z: Math.floor(b.z / size) * size, size };
    };
    const showHover = (b: Block | null, erase: boolean) => {
      if (!b || panning) {
        hover?.remove();
        hover = null;
        return;
      }
      const c = cellOf(b);
      const bounds = L.latLngBounds(toLatLng(c.x, c.z), toLatLng(c.x + c.size, c.z + c.size));
      const color = erase ? "#e5534b" : "#e7e2d6";
      if (!hover) hover = L.rectangle(bounds, { weight: 1.5, dashArray: "4 3", fillOpacity: 0.12, interactive: false }).addTo(m);
      hover.setBounds(bounds);
      hover.setStyle({ color, fillColor: color });
    };
    const paintCell = (b: Block) => {
      const c = cellOf(b);
      const key = `${c.x},${c.z},${c.size}`;
      if (done.has(key) || !stroke) return;
      done.add(key);
      applyChunks(c.x / 16, c.z / 16, (c.x + c.size) / 16, (c.z + c.size) / 16, on, stroke);
    };
    // Fill the gaps between pointer events so a fast drag leaves no holes.
    const paintTo = (b: Block) => {
      if (last) {
        const step = BRUSHES[markRef.current.brush].blocks / 2;
        const n = Math.ceil(Math.max(Math.abs(b.x - last.x), Math.abs(b.z - last.z)) / step);
        for (let i = 1; i < n; i++) paintCell({ x: Math.floor(last.x + ((b.x - last.x) * i) / n), z: Math.floor(last.z + ((b.z - last.z) * i) / n) });
      }
      paintCell(b);
      last = b;
    };
    const blockOf = (e: PointerEvent) => blockAt(m.mouseEventToLatLng(e as unknown as MouseEvent));

    const onDown = (e: PointerEvent) => {
      if (panning || (e.button !== 0 && e.button !== 2)) return;
      e.preventDefault();
      try {
        box.setPointerCapture(e.pointerId); // keep painting if the drag leaves the map
      } catch {
        /* pointer already gone */
      }
      on = e.button === 0 && !markRef.current.erasing;
      stroke = [];
      done.clear();
      last = null;
      const b = blockOf(e);
      showHover(b, !on);
      paintTo(b);
    };
    const onMove = (e: PointerEvent) => {
      const b = blockOf(e);
      showHover(b, stroke ? !on : markRef.current.erasing);
      if (stroke) paintTo(b);
    };
    const onUp = () => {
      if (!stroke) return;
      commit(stroke);
      stroke = null;
    };
    const onLeave = () => {
      if (!stroke) showHover(null, false);
    };
    const onContext = (e: Event) => e.preventDefault();
    const typing = (e: KeyboardEvent) => e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMarking(false);
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !typing(e)) {
        e.preventDefault();
        undo();
      } else if (e.key === " " && !typing(e)) {
        e.preventDefault();
        if (panning || stroke) return;
        panning = true;
        showHover(null, false);
        box.classList.remove("sm-marking");
        m.dragging.enable();
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key !== " " || !panning) return;
      e.preventDefault();
      panning = false;
      m.dragging.disable();
      box.classList.add("sm-marking");
    };

    box.addEventListener("pointerdown", onDown);
    box.addEventListener("pointermove", onMove);
    box.addEventListener("pointerup", onUp);
    box.addEventListener("pointercancel", onUp);
    box.addEventListener("pointerleave", onLeave);
    box.addEventListener("contextmenu", onContext);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      onUp();
      hover?.remove();
      box.removeEventListener("pointerdown", onDown);
      box.removeEventListener("pointermove", onMove);
      box.removeEventListener("pointerup", onUp);
      box.removeEventListener("pointercancel", onUp);
      box.removeEventListener("pointerleave", onLeave);
      box.removeEventListener("contextmenu", onContext);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      box.classList.remove("sm-marking");
      m.dragging.enable();
      setConfirmClear(false);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [marking]);

  function dropPinAndCenter(x: number, z: number) {
    const m = map.current;
    if (!m) return;
    setPinSaved({ x, z });
    setGoto(`${x} ${z}`);
    m.setView(toLatLng(x + 0.5, z + 0.5), Math.max(m.getZoom(), PIN_MIN_ZOOM));
  }

  function copyTp(x: number, z: number) {
    navigator.clipboard.writeText(`/tp @s ${x} ~ ${z}`).then(
      () => props.onNotify(`Copied /tp @s ${x} ~ ${z}`),
      () => props.onNotify("Couldn't copy to the clipboard"),
    );
  }

  // World change invalidates every marker.
  useEffect(() => {
    structLayer.current?.clearLayers();
    markers.current.clear();
  }, [worldKey]);

  useEffect(() => {
    refreshStructures();
  }, [worldKey, layers.join(","), structureTypes, props.endShipsOnly]); // eslint-disable-line react-hooks/exhaustive-deps

  // Spawn + strongholds in the Overworld, gateways in the End.
  useEffect(() => {
    const group = specialLayer.current;
    if (!group) return;
    group.clearLayers();
    let alive = true;
    const w = world;
    if (w.dim === "end" && props.showGateways) {
      api.endGateways(w).then((list) => {
        if (alive) addGateways(group, list);
      }).catch((e) => props.onNotify(`Couldn't find the End gateways: ${e}`));
    }
    if (w.dim !== "overworld") return () => {
      alive = false;
    };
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
  }, [worldKey, showSpawn, showStrongholds, props.showGateways, savedId, saved?.matches]); // eslint-disable-line react-hooks/exhaustive-deps

  /** Each main-island gateway, numbered by the dragon kill that opens it, with
   *  a faint line out to the outer gateway it leads to. */
  function addGateways(group: L.LayerGroup, list: EndGateway[]) {
    list.forEach((g, i) => {
      const n = i + 1;
      const opens = () => [textLine(`Opens after dragon kill ${n}. The portal is at Y 75.`)];
      group.addLayer(makeMarker("gateway", `Gateway ${n}`, g.x, g.z, 800 - i, opens, { label: String(n) }));
      if (!g.exit) return;
      const [ex, ez, ground] = g.exit;
      group.addLayer(L.polyline([toLatLng(g.x + 0.5, g.z + 0.5), toLatLng(ex + 0.5, ez + 0.5)], {
        color: "#f0d6ff", weight: 1.5, opacity: 0.8, dashArray: "3 7", interactive: false,
      }));
      const about = () => [
        textLine(`Where gateway ${n} leads. The gateway appears the first time someone goes through, floating near Y ${ground + 10}.`),
        ...(g.builtIsland ? [textLine("There's no land here, so the game builds a small island for it.")] : []),
      ];
      // The /tp lands on the highest block, under the gateway rather than in it.
      group.addLayer(makeMarker("gateway_exit", `Exit of gateway ${n}`, ex, ez, 700 - i, about, { y: ground + 2, label: String(n) }));
    });
  }

  function textLine(text: string) {
    const d = document.createElement("div");
    d.className = "text-[12px] text-ash max-w-56";
    d.textContent = text;
    return d;
  }

  function makeMarker(
    kind: MarkerKind, title: string, x: number, z: number, zOffset = 0,
    extra: () => HTMLElement[] = () => [], opts: { y?: number; label?: string } = {},
  ) {
    const icon = L.divIcon({ html: markerHtml(kind, opts.label), className: "", iconSize: [22, 22], iconAnchor: [11, 11] });
    const mk = L.marker(toLatLng(x + 0.5, z + 0.5), { icon, title, zIndexOffset: zOffset, keyboard: false });
    mk.bindPopup(() => popupContent(title, x, z, extra(), opts.y ?? null), { closeButton: false, offset: [0, -6] });
    return mk;
  }

  /** Popup lines for an End City's ship: where the elytra is, and a /tp straight to it. */
  function shipExtra(sx: number, sz: number) {
    return () => {
      const line = document.createElement("div");
      line.className = "tnum text-[12px] text-ash";
      line.textContent = `Ship with elytra at X ${fmt.format(sx)}   Z ${fmt.format(sz)}`;
      const b = document.createElement("button");
      b.className = "btn text-[12px] py-1";
      b.textContent = "Copy /tp to the ship";
      b.onclick = () => {
        navigator.clipboard.writeText(tpCommand({ x: sx, y: null, z: sz })).then(
          () => (b.textContent = "Copied"),
          () => (b.textContent = "Copy failed"),
        );
      };
      return [line, b];
    };
  }

  function popupContent(title: string, x: number, z: number, extra: HTMLElement[] = [], y: number | null = null, extraFirst = false) {
    const dim = propsRef.current.world.dim;
    const root = document.createElement("div");
    root.className = "flex flex-col gap-1.5 min-w-40";
    const h = document.createElement("div");
    h.className = "font-semibold text-[14px]";
    h.textContent = title;
    const c = document.createElement("div");
    c.className = "tnum text-ash";
    c.textContent = y === null ? `X ${fmt.format(x)}   Z ${fmt.format(z)}` : `X ${fmt.format(x)}   Y ${fmt.format(y)}   Z ${fmt.format(z)}`;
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
      navigator.clipboard.writeText(tpCommand({ x, y, z })).then(
        () => (b.textContent = "Copied"),
        () => (b.textContent = "Copy failed"),
      );
    };
    if (extraFirst) root.append(...extra, b);
    else root.append(b, ...extra);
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
      if (regions > (t.regionBlocks <= 16 ? CLIENT_CHUNK_LIMIT : CLIENT_REGION_LIMIT)) status[t.kind] = "zoom";
      else ask.push(t.kind);
    }
    const seq = ++fetchSeq.current;
    type Hit = { kind: StructureKind; x: number; z: number; ship?: [number, number] | null };
    const apply = (hits: Hit[]) => {
      const next = new Map<string, L.Marker>();
      const names = new Map(p.structureTypes.map((t) => [t.kind, t.name]));
      for (const h of hits) {
        const key = `${h.kind}:${h.x}:${h.z}`;
        let mk = markers.current.get(key);
        if (!mk) {
          mk = h.ship
            ? makeMarker("end_ship", "End City with a ship", h.x, h.z, 100, shipExtra(h.ship[0], h.ship[1]))
            : makeMarker(h.kind, h.kind === "end_city" && h.ship === null ? "End City, no ship" : names.get(h.kind) ?? h.kind, h.x, h.z);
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
        const hits: Hit[] = [];
        for (const r of res) {
          status[r.kind] = r.tooMany ? "zoom" : "shown";
          r.hits.forEach(([x, z], i) => {
            const ship = r.ships ? r.ships[i] ?? null : undefined;
            if (p.endShipsOnly && r.kind === "end_city" && !ship) return;
            hits.push({ kind: r.kind, x, z, ship });
          });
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
    dropPinAndCenter(x, z);
  }

  const colorOf = (b: { id: number } | null) => {
    const c = b ? props.biomes.find((info) => info.id === b.id)?.color : undefined;
    return c ? `rgb(${c.join(",")})` : "transparent";
  };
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
          {props.onView3D && (
            <>
              <div className="h-px bg-stone" />
              <button
                className="grid h-9 w-9 place-items-center hover:bg-stone"
                aria-label="View in 3D"
                title="View in 3D (the pin, or the middle of the map)"
                onClick={() => {
                  const at = pinRef.current ?? (() => { const c = map.current!.getCenter(); return { x: Math.round(c.lng), z: Math.round(-c.lat) }; })();
                  props.onView3D?.(at.x, at.z);
                }}
              >
                <Box size={16} />
              </button>
            </>
          )}
          {home && (
            <>
              <div className="h-px bg-stone" />
              <button
                className="grid h-9 w-9 place-items-center hover:bg-stone"
                aria-label={`Go home (${home.name})`}
                title={`Go home: ${home.name}`}
                onClick={() => propsRef.current.onGoHome()}
              >
                <Home size={16} />
              </button>
            </>
          )}
          <div className="h-px bg-stone" />
          <button
            className={`grid h-9 w-9 place-items-center ${marking ? "bg-lapis text-white hover:bg-lapis-hi" : "hover:bg-stone"}`}
            aria-label="Mark searched areas"
            title="Mark searched areas"
            aria-pressed={marking}
            onClick={() => setMarking(!marking)}
          >
            <SquareCheckBig size={16} />
          </button>
        </div>
      </div>

      {/* Mark searched areas */}
      {marking && (
        <div role="toolbar" aria-label="Mark searched areas" className="absolute right-[60px] top-[58px] z-[500] w-[296px] rounded-[10px] border border-stone bg-deepslate/95 p-3 text-sm shadow-lg shadow-black/30 backdrop-blur">
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-[14px] font-semibold">Mark searched areas</h2>
            <button className="btn btn-primary py-1 text-[13px]" onClick={() => setMarking(false)}>Done</button>
          </div>
          <div className="mt-2.5 flex flex-col gap-1.5 text-[13px]">
            <Segmented<Brush>
              label="Brush size"
              value={brush}
              onChange={setBrush}
              options={(Object.keys(BRUSHES) as Brush[]).map((b) => ({ value: b, label: BRUSHES[b].label, title: BRUSHES[b].title }))}
            />
            <Segmented
              label="Brush mode"
              value={erasing ? "erase" : "mark"}
              onChange={(v) => setErasing(v === "erase")}
              options={[{ value: "mark", label: "Mark searched" }, { value: "erase", label: "Erase" }]}
            />
          </div>
          <div className="mt-2.5 flex items-center justify-between gap-2">
            <span className="tnum text-[13px] text-ash">
              {searchedCount === 0 ? "Nothing marked yet" : `${fmt.format(searchedCount)} chunk${searchedCount === 1 ? "" : "s"} searched`}
            </span>
            <span className="flex items-center gap-1">
              <button className="flex items-center gap-1 rounded-md px-2 py-1 text-[13px] text-ash hover:bg-slab hover:text-bone disabled:opacity-40 disabled:hover:bg-transparent" disabled={undoCount === 0} onClick={undo} title="Undo (Ctrl Z)">
                <Undo2 size={13} aria-hidden /> Undo
              </button>
              {searchedCount > 0 && (
                <button
                  className={`rounded-md px-2 py-1 text-[13px] ${confirmClear ? "bg-redstone/20 text-bone" : "text-ash hover:bg-slab hover:text-bone"}`}
                  onClick={() => (confirmClear ? clearSearched() : setConfirmClear(true))}
                  onBlur={() => setConfirmClear(false)}
                >
                  {confirmClear ? "Clear all?" : "Clear"}
                </button>
              )}
            </span>
          </div>
          <p className="mt-2 border-t border-stone pt-2 text-[12px] leading-snug text-ash">
            Drag across the map to mark it. Right-drag erases. Hold Space to move the map, Esc when you're done.
          </p>
        </div>
      )}

      {/* Pinned spot */}
      {pin && (
        <div className="absolute bottom-[62px] left-4 z-[500] flex items-center gap-2.5 rounded-[10px] border border-stone bg-deepslate/95 py-1 pl-2.5 pr-1 text-sm shadow-lg shadow-black/30">
          <MapPin size={15} className="flex-none text-lapis-hi" aria-hidden />
          <button
            className="tnum rounded-md px-1 py-1 hover:bg-slab"
            title="Center the map on the pin"
            onClick={() => map.current?.panTo(toLatLng(pin.x + 0.5, pin.z + 0.5))}
          >
            <span className="text-ash">X</span> {fmt.format(pin.x)} <span className="ml-1 text-ash">Z</span> {fmt.format(pin.z)}
          </button>
          {props.world.dim === "nether" && (
            <span className="tnum text-ash">Overworld {fmt.format(pin.x * 8)}, {fmt.format(pin.z * 8)}</span>
          )}
          {pinBiome && (
            <span className="flex items-center gap-1.5 border-l border-stone pl-2.5">
              <span className="h-3 w-3 rounded-[3px] ring-1 ring-black/40" style={{ background: colorOf(pinBiome) }} />
              {pinBiome.name}
            </span>
          )}
          <span className="flex items-center border-l border-stone pl-1">
            {(() => {
              const done = searched.current.has(pin.x >> 4, pin.z >> 4);
              return (
                <button
                  className={`flex items-center gap-1 rounded-md px-2 py-1 text-[13px] hover:bg-slab ${done ? "text-bone" : "text-ash hover:text-bone"}`}
                  aria-pressed={done}
                  title={done ? "This chunk is marked as searched. Click to unmark it." : "Mark this chunk as searched"}
                  onClick={() => toggleChunk(pin.x >> 4, pin.z >> 4)}
                >
                  {done ? <SquareCheckBig size={13} aria-hidden /> : <Square size={13} aria-hidden />} Searched
                </button>
              );
            })()}
            <button className="flex items-center gap-1 rounded-md px-2 py-1 text-[13px] text-ash hover:bg-slab hover:text-bone" title="Save this spot as a waypoint" onClick={() => props.onAddWaypoint(pin.x, pin.z)}>
              <Flag size={13} aria-hidden /> Waypoint
            </button>
            <button className="flex items-center gap-1 rounded-md px-2 py-1 text-[13px] text-ash hover:bg-slab hover:text-bone" onClick={() => copyTp(pin.x, pin.z)}>
              <Copy size={13} aria-hidden /> /tp
            </button>
            {props.onView3D && (
              <button className="flex items-center gap-1 rounded-md px-2 py-1 text-[13px] text-ash hover:bg-slab hover:text-bone" title="See the land around the pin in 3D" onClick={() => props.onView3D?.(pin.x, pin.z)}>
                <Box size={13} aria-hidden /> 3D
              </button>
            )}
            <button className="grid h-7 w-7 place-items-center rounded-md text-ash hover:bg-slab hover:text-bone" aria-label="Remove pin" title="Remove pin" onClick={() => setPinSaved(null)}>
              <X size={15} />
            </button>
          </span>
        </div>
      )}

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
                  style={{ background: colorOf(biome) }}
                />
                {biome.name}
              </span>
            )}
          </>
        ) : (
          <span className="text-ash">{marking ? "Drag across the map to mark chunks as searched." : "Point at the map to read coordinates. Click to drop a pin, right-click to add a waypoint."}</span>
        )}
      </div>
      <div className="pointer-events-none absolute bottom-4 right-4 z-[500] rounded-md bg-deepslate/80 px-2 py-1 text-xs text-ash tnum">
        {bpp >= 1 ? `1 pixel = ${fmt.format(bpp)} block${bpp === 1 ? "" : "s"}` : `1 block = ${fmt.format(1 / bpp)} pixels`}
        {props.showSlime && props.world.dim === "overworld" && zoom < SLIME_MIN_ZOOM && "  Zoom in for slime chunks"}
      </div>
    </div>
  );
});

