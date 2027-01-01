import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { ArrowLeft, LoaderCircle, RotateCcw } from "lucide-react";
import { api, fmt, readTerrain, type BiomeInfo, type StructureKind, type StructureTypeInfo, type Terrain, type World } from "../lib/api";
import { MARKERS } from "../lib/structures";
import { END_STONE, SEABED, SNOW, STONE, groundColor, mix, rocky } from "../lib/terrainColors";
import type { Waypoint } from "../lib/waypoints";
import { Segmented } from "./controls";
import { load, save } from "../lib/persist";

interface Props {
  world: World;
  /** Height the map samples biomes at. */
  y: number;
  biomes: BiomeInfo[];
  at: { x: number; z: number };
  layers: StructureKind[];
  structureTypes: StructureTypeInfo[];
  waypoints: Waypoint[];
  showWaypoints: boolean;
  onClose(): void;
}

type Size = "256" | "512" | "1024" | "2048";
const SIZES: { value: Size; label: string; title: string }[] = [
  { value: "256", label: "256", title: "256 blocks across, every block" },
  { value: "512", label: "512", title: "512 blocks across" },
  { value: "1024", label: "1,024", title: "1,024 blocks across" },
  { value: "2048", label: "2,048", title: "2,048 blocks across" },
];
const SEA = 63;

/** What the scene needs to know about the loaded grid. */
interface Built {
  t: Terrain;
  /** Block at the scene origin. */
  cx: number;
  cz: number;
  base: number;
  exag: number;
  mesh: THREE.Mesh;
}

interface Hover { x: number; y: number; z: number; biome: string; title?: string }

export default function Terrain3D(p: Props) {
  const host = useRef<HTMLDivElement>(null);
  const three = useRef<{ renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera; controls: OrbitControls; sun: THREE.DirectionalLight; dirty: () => void } | null>(null);
  const world = useRef<THREE.Group | null>(null);
  const built = useRef<Built | null>(null);
  const markers = useRef<THREE.Object3D[]>([]);
  // The area size and height scale are remembered between visits.
  const [prefs] = useState(() => load<{ size: Size; exag: number }>("3d", { size: "512", exag: 1.2 }));
  const [size, setSize] = useState<Size>(SIZES.some((s) => s.value === prefs.size) ? prefs.size : "512");
  const [exag, setExag] = useState(Math.min(3, Math.max(1, Number(prefs.exag) || 1.2)));
  useEffect(() => save("3d", { size, exag }), [size, exag]);
  const [terrain, setTerrain] = useState<Terrain | null>(null);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [hover, setHover] = useState<Hover | null>(null);
  const [resetTick, setResetTick] = useState(0);
  const end = p.world.dim === "end";
  const biomeById = useRef(new Map<number, BiomeInfo>());
  biomeById.current = new Map(p.biomes.map((b) => [b.id, b]));

  // ---------- renderer, once ----------
  useEffect(() => {
    const el = host.current!;
    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.05;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    el.append(renderer.domElement);

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(42, 1, 1, 10000);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.maxPolarAngle = Math.PI * 0.47;
    controls.screenSpacePanning = false;

    scene.add(new THREE.HemisphereLight(end ? 0xb9a8d6 : 0xcfe3ff, end ? 0x1a1424 : 0x5b4c39, end ? 1.1 : 1.35));
    const sun = new THREE.DirectionalLight(end ? 0xf0e6ff : 0xfff1dc, end ? 1.6 : 2.4);
    sun.castShadow = true;
    sun.shadow.mapSize.set(2048, 2048);
    sun.shadow.bias = -0.0004;
    sun.shadow.normalBias = 0.6;
    scene.add(sun, sun.target);

    let needs = true;
    const dirty = () => (needs = true);
    controls.addEventListener("change", dirty);
    renderer.setAnimationLoop(() => {
      if (controls.update() || needs) {
        renderer.render(scene, camera);
        needs = false;
      }
    });
    const ro = new ResizeObserver(() => {
      const { clientWidth: w, clientHeight: h } = el;
      renderer.setSize(w, h);
      camera.aspect = w / Math.max(h, 1);
      camera.updateProjectionMatrix();
      needs = true;
    });
    ro.observe(el);
    three.current = { renderer, scene, camera, controls, sun, dirty };
    return () => {
      ro.disconnect();
      renderer.setAnimationLoop(null);
      controls.dispose();
      scene.traverse((o) => {
        const m = o as THREE.Mesh;
        m.geometry?.dispose();
        const mat = m.material as THREE.Material | THREE.Material[] | undefined;
        (Array.isArray(mat) ? mat : mat ? [mat] : []).forEach((x) => x.dispose());
      });
      renderer.dispose();
      renderer.domElement.remove();
      three.current = null;
    };
  }, [end]);

  // ---------- terrain data ----------
  useEffect(() => {
    let alive = true;
    setBusy(true);
    setError(null);
    api.terrain3d(p.world, p.at.x, p.at.z, Number(size), p.y).then(
      (buf) => alive && (setTerrain(readTerrain(buf)), setBusy(false)),
      (e) => alive && (setError(String(e)), setBusy(false)),
    );
    return () => {
      alive = false;
    };
  }, [p.world, p.at.x, p.at.z, size, p.y]);

  // ---------- scene from data ----------
  useEffect(() => {
    const th = three.current;
    if (!th || !terrain) return;
    if (world.current) {
      th.scene.remove(world.current);
      world.current.traverse((o) => {
        const m = o as THREE.Mesh;
        m.geometry?.dispose();
        (m.material as THREE.Material | undefined)?.dispose?.();
      });
    }
    const g = new THREE.Group();
    const b = buildTerrain(terrain, exag, end, biomeById.current);
    g.add(b.mesh);
    if (!end) {
      g.add(buildWalls(terrain, b, exag));
      g.add(buildWater(terrain, b, exag));
    }
    th.scene.add(g);
    world.current = g;
    const prev = built.current;
    built.current = b;

    const span = (terrain.n - 1) * terrain.step;
    th.scene.background = new THREE.Color(end ? 0x0d0b14 : 0xaecbe8);
    th.scene.fog = new THREE.Fog(end ? 0x0d0b14 : 0xaecbe8, span * 1.4, span * 4);
    th.sun.position.set(-0.55 * span, 0.9 * span, -0.35 * span);
    const sc = th.sun.shadow.camera;
    sc.left = sc.bottom = -span * 0.75;
    sc.right = sc.top = span * 0.75;
    sc.near = 1;
    sc.far = span * 3;
    sc.updateProjectionMatrix();
    th.camera.near = Math.max(0.5, span / 2000);
    th.camera.far = span * 8;
    th.camera.updateProjectionMatrix();
    th.controls.minDistance = span * 0.03;
    th.controls.maxDistance = span * 2.5;

    // A new place or size frames the view; a new height scale keeps it.
    const sameGrid = prev && prev.t === terrain;
    if (!sameGrid) frame(th.camera, th.controls, terrain, b);
    th.dirty();
  }, [terrain, exag, end]);

  useEffect(() => {
    const th = three.current;
    const b = built.current;
    if (th && b) {
      frame(th.camera, th.controls, b.t, b);
      th.dirty();
    }
  }, [resetTick]);

  // ---------- structures, waypoints and the centre ----------
  useEffect(() => {
    const th = three.current;
    const b = built.current;
    const g = world.current;
    if (!th || !b || !g) return;
    let alive = true;
    markers.current.forEach((m) => g.remove(m));
    markers.current = [];
    const t = b.t;
    const span = (t.n - 1) * t.step;
    const r = Math.max(2.5, span / 150);
    const place = (obj: THREE.Object3D, x: number, z: number, lift: number) => {
      const h = heightAt(b, x, z);
      obj.position.set(x + 0.5 - b.cx, (h - b.base) * b.exag + lift, z + 0.5 - b.cz);
      g.add(obj);
      markers.current.push(obj);
    };
    const pole = (color: string, title: string, x: number, z: number, shape: "ball" | "diamond" | "pin") => {
      const o = new THREE.Group();
      const height = r * 5;
      const stick = new THREE.Mesh(new THREE.CylinderGeometry(r * 0.12, r * 0.12, height, 6), new THREE.MeshStandardMaterial({ color: 0x20242a }));
      stick.position.y = height / 2;
      const headGeo = shape === "diamond" ? new THREE.OctahedronGeometry(r * 1.1) : shape === "pin" ? new THREE.ConeGeometry(r * 0.9, r * 2.2, 16) : new THREE.SphereGeometry(r, 20, 14);
      const head = new THREE.Mesh(headGeo, new THREE.MeshStandardMaterial({ color, roughness: 0.5, emissive: color, emissiveIntensity: 0.18 }));
      head.position.y = height + (shape === "pin" ? r * 1.1 : r * 0.6);
      if (shape === "pin") head.rotation.x = Math.PI;
      head.castShadow = stick.castShadow = true;
      head.userData.title = title;
      o.add(stick, head);
      place(o, x, z, 0);
    };

    pole("#e5534b", `Centre: ${fmt.format(p.at.x)}, ${fmt.format(p.at.z)}`, p.at.x, p.at.z, "pin");
    if (p.showWaypoints) {
      for (const w of p.waypoints) if (w.dim === p.world.dim && w.visible && inGrid(t, w.x, w.z)) pole(w.color, w.name, w.x, w.z, "diamond");
    }
    const kinds = p.structureTypes.filter((s) => s.dim === p.world.dim && p.layers.includes(s.kind)).map((s) => s.kind);
    const names = new Map(p.structureTypes.map((s) => [s.kind, s.name]));
    if (kinds.length) {
      const rect = { x0: t.x0, z0: t.z0, x1: t.x0 + span, z1: t.z0 + span };
      api.structures(p.world, rect, kinds).then((res) => {
        if (!alive || built.current !== b) return;
        for (const k of res) for (const [x, z] of k.hits) if (inGrid(t, x, z)) pole(MARKERS[k.kind].color, names.get(k.kind) ?? k.kind, x, z, "ball");
        th.dirty();
      }).catch(() => {});
    }
    th.dirty();
    return () => {
      alive = false;
    };
  }, [terrain, exag, p.layers, p.structureTypes, p.waypoints, p.showWaypoints, p.at.x, p.at.z]); // eslint-disable-line react-hooks/exhaustive-deps

  // ---------- hover readout, double-click to look at a spot ----------
  useEffect(() => {
    const th = three.current;
    if (!th) return;
    const el = th.renderer.domElement;
    const ray = new THREE.Raycaster();
    const ndc = new THREE.Vector2();
    let frameReq = 0;
    let last: PointerEvent | MouseEvent | null = null;
    const pick = (e: PointerEvent | MouseEvent) => {
      const b = built.current;
      if (!b) return null;
      const rect = el.getBoundingClientRect();
      ndc.set(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
      ray.setFromCamera(ndc, th.camera);
      const heads = markers.current.flatMap((m) => m.children.filter((c) => c.userData.title));
      const mk = ray.intersectObjects(heads, false)[0];
      const hit = ray.intersectObject(b.mesh, false)[0];
      if (!hit) return mk ? { point: null, title: mk.object.userData.title as string } : null;
      return { point: hit.point, title: mk?.object.userData.title as string | undefined };
    };
    const onMove = (e: PointerEvent) => {
      last = e;
      if (frameReq) return;
      frameReq = requestAnimationFrame(() => {
        frameReq = 0;
        const b = built.current;
        const r = last && pick(last);
        if (!b || !r) return setHover(null);
        if (!r.point) return setHover((h) => (h ? { ...h, title: r.title } : null));
        const x = Math.floor(r.point.x + b.cx), z = Math.floor(r.point.z + b.cz);
        const id = biomeAt(b.t, x, z);
        setHover({ x, z, y: heightAt(b, x, z), biome: biomeById.current.get(id)?.name ?? "", title: r.title });
      });
    };
    const onDbl = (e: MouseEvent) => {
      const r = pick(e);
      if (r?.point) {
        th.controls.target.copy(r.point);
        th.dirty();
      }
    };
    const onLeave = () => setHover(null);
    el.addEventListener("pointermove", onMove);
    el.addEventListener("dblclick", onDbl);
    el.addEventListener("pointerleave", onLeave);
    return () => {
      cancelAnimationFrame(frameReq);
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("dblclick", onDbl);
      el.removeEventListener("pointerleave", onLeave);
    };
  }, [end]);

  // Esc goes back to the map.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !(e.target instanceof HTMLInputElement)) p.onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [p.onClose]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="absolute inset-0 z-[700] bg-void" role="region" aria-label="3D view">
      <div ref={host} className="absolute inset-0" />

      <div className="absolute left-4 top-4 flex flex-wrap items-center gap-2">
        <button className="btn bg-deepslate/95 shadow-lg shadow-black/30" onClick={p.onClose}>
          <ArrowLeft size={15} /> Back to map
        </button>
        <div className="flex items-center gap-3 rounded-[10px] border border-stone bg-deepslate/95 px-3 py-1.5 text-sm shadow-lg shadow-black/30">
          <span className="tnum">
            <span className="text-ash">Around</span> {fmt.format(p.at.x)}, {fmt.format(p.at.z)}
          </span>
          <Segmented<Size> label="Area in blocks" value={size} options={SIZES} onChange={setSize} />
          <label className="flex items-center gap-2 text-ash">
            Height
            <input
              type="range" min={1} max={3} step={0.1} value={exag} aria-label="Height scale"
              onChange={(e) => setExag(Number(e.target.value))} className="w-24 accent-[var(--color-lapis)]"
            />
            <span className="tnum w-8 text-bone">×{exag.toFixed(1)}</span>
          </label>
          <button className="grid h-7 w-7 place-items-center rounded-md text-ash hover:bg-stone hover:text-bone" aria-label="Reset the view" title="Reset the view" onClick={() => setResetTick((n) => n + 1)}>
            <RotateCcw size={14} />
          </button>
        </div>
      </div>

      {(busy || error) && (
        <div className="absolute inset-0 grid place-items-center">
          <div className="flex items-center gap-2.5 rounded-[10px] border border-stone bg-deepslate/95 px-4 py-3 text-sm shadow-xl shadow-black/40">
            {busy ? <><LoaderCircle size={16} className="animate-spin text-ash" /> Generating terrain…</> : <span className="text-redstone">Couldn't build the 3D view: {error}</span>}
          </div>
        </div>
      )}

      <div className="pointer-events-none absolute bottom-4 left-4 flex items-center gap-3 rounded-[10px] border border-stone bg-deepslate/95 px-3 py-2 text-sm shadow-lg shadow-black/30">
        {hover ? (
          <>
            {hover.title && <span className="font-semibold">{hover.title}</span>}
            <span className="tnum"><span className="text-ash">X</span> {fmt.format(hover.x)}</span>
            <span className="tnum"><span className="text-ash">Y</span> {fmt.format(hover.y)}</span>
            <span className="tnum"><span className="text-ash">Z</span> {fmt.format(hover.z)}</span>
            {hover.biome && <span className="border-l border-stone pl-3 text-ash">{hover.biome}</span>}
          </>
        ) : (
          <span className="text-ash">Drag to turn, right-drag to move, scroll to zoom. Double-click to look at a spot.</span>
        )}
      </div>
      <div className="pointer-events-none absolute bottom-4 right-4 max-w-[22rem] rounded-md bg-deepslate/80 px-2 py-1 text-right text-xs text-ash">
        Ground shape from the seed. Water is drawn at sea level; trees, lakes and buildings aren't shown.
      </div>
    </div>
  );
}

function inGrid(t: Terrain, x: number, z: number) {
  const span = (t.n - 1) * t.step;
  return x >= t.x0 && z >= t.z0 && x <= t.x0 + span && z <= t.z0 + span;
}

function sampleIndex(t: Terrain, x: number, z: number) {
  const i = Math.min(t.n - 1, Math.max(0, Math.round((x - t.x0) / t.step)));
  const j = Math.min(t.n - 1, Math.max(0, Math.round((z - t.z0) / t.step)));
  return j * t.n + i;
}

function heightAt(b: Built, x: number, z: number) {
  return b.t.heights[sampleIndex(b.t, x, z)];
}

function biomeAt(t: Terrain, x: number, z: number) {
  return t.biomes[sampleIndex(t, x, z)];
}

/** Small per-vertex brightness jitter so flat ground doesn't look like plastic. */
function jitter(i: number, j: number) {
  let h = (i * 374761393 + j * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return (((h ^ (h >>> 16)) & 0xffff) / 0xffff - 0.5) * 0.07;
}

function buildTerrain(t: Terrain, exag: number, end: boolean, biomes: Map<number, BiomeInfo>): Built {
  const { n, step } = t;
  const span = (n - 1) * step;
  const cx = t.x0 + span / 2;
  const cz = t.z0 + span / 2;
  const base = end ? 50 : SEA;
  const pos = new Float32Array(n * n * 3);
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const k = j * n + i;
      const h = t.heights[k];
      // The End's void drops away so missing ground doesn't read as a floor.
      const y = end && h <= 0 ? -200 : h;
      pos[k * 3] = t.x0 + i * step - cx;
      pos[k * 3 + 1] = (y - base) * exag;
      pos[k * 3 + 2] = t.z0 + j * step - cz;
    }
  }
  const idx: number[] = [];
  for (let j = 0; j < n - 1; j++) {
    for (let i = 0; i < n - 1; i++) {
      const a = j * n + i, b = a + 1, c = a + n, d = c + 1;
      if (end && (t.heights[a] <= 0 || t.heights[b] <= 0 || t.heights[c] <= 0 || t.heights[d] <= 0)) continue;
      idx.push(a, c, b, b, c, d);
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
  geo.setIndex(idx);
  geo.computeVertexNormals();

  const normals = geo.getAttribute("normal") as THREE.BufferAttribute;
  const col = new Float32Array(n * n * 3);
  const c = new THREE.Color();
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const k = j * n + i;
      const h = t.heights[k];
      const key = biomes.get(t.biomes[k])?.key ?? "";
      let rgb = end ? END_STONE : groundColor(key);
      if (!end) {
        const ny = normals.getY(k);
        // Steep ground shows rock; high ground turns to stone, then snow.
        if (rocky(key)) rgb = mix(rgb, STONE, (0.8 - ny) * 3.2);
        rgb = mix(rgb, STONE, (h - 175) / 45);
        rgb = mix(rgb, SNOW, (h - 215) / 25);
        if (h < SEA - 1 && !/ocean|river/.test(key)) rgb = mix(rgb, SEABED, 0.75);
      }
      const f = 1 + jitter(i, j);
      c.setRGB((rgb[0] / 255) * f, (rgb[1] / 255) * f, (rgb[2] / 255) * f, THREE.SRGBColorSpace);
      col[k * 3] = c.r;
      col[k * 3 + 1] = c.g;
      col[k * 3 + 2] = c.b;
    }
  }
  geo.setAttribute("color", new THREE.BufferAttribute(col, 3));
  const mesh = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.93, metalness: 0 }));
  mesh.castShadow = mesh.receiveShadow = true;
  return { t, cx, cz, base, exag, mesh };
}

/** Earth-coloured sides down to a floor, so the area reads as a cut-out block. */
function buildWalls(t: Terrain, b: Built, exag: number) {
  const { n } = t;
  let lo = Infinity;
  for (const h of t.heights) lo = Math.min(lo, h);
  const floor = (Math.min(lo, SEA) - 12 - b.base) * exag;
  const pos = b.mesh.geometry.getAttribute("position") as THREE.BufferAttribute;
  const edge: number[] = [];
  for (let i = 0; i < n; i++) edge.push(i); // north
  for (let j = 1; j < n; j++) edge.push(j * n + n - 1); // east
  for (let i = n - 2; i >= 0; i--) edge.push((n - 1) * n + i); // south
  for (let j = n - 2; j >= 0; j--) edge.push(j * n); // west
  const verts: number[] = [];
  const cols: number[] = [];
  const top = new THREE.Color(0x6b5640).convertSRGBToLinear();
  const bottom = new THREE.Color(0x2b2622).convertSRGBToLinear();
  for (let e = 0; e < edge.length - 1; e++) {
    const a = edge[e], c = edge[e + 1];
    const ax = pos.getX(a), ay = pos.getY(a), az = pos.getZ(a);
    const cx = pos.getX(c), cy = pos.getY(c), cz = pos.getZ(c);
    // Two triangles facing outward (edges run clockwise seen from above).
    verts.push(ax, ay, az, ax, floor, az, cx, cy, cz, cx, cy, cz, ax, floor, az, cx, floor, cz);
    for (const v of [top, bottom, top, top, bottom, bottom]) cols.push(v.r, v.g, v.b);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute(verts, 3));
  geo.setAttribute("color", new THREE.Float32BufferAttribute(cols, 3));
  geo.computeVertexNormals();
  // A little self-light: the walls mostly face away from the sun and would read as black.
  const m = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 1, side: THREE.DoubleSide, emissive: 0x3a2e22, emissiveIntensity: 0.55 }));
  m.receiveShadow = true;
  return m;
}

/** Sea-level water as a translucent block over everything below Y 63. */
function buildWater(t: Terrain, b: Built, exag: number) {
  const span = (t.n - 1) * t.step;
  let lo = Infinity;
  for (const h of t.heights) lo = Math.min(lo, h);
  const depth = (SEA - (Math.min(lo, SEA) - 12)) * exag;
  // A hair wider than the ground so its sides sit just outside the earth walls.
  const geo = new THREE.BoxGeometry(span + 0.6, depth, span + 0.6);
  const m = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({
    color: 0x2f6fb3, transparent: true, opacity: 0.62, roughness: 0.15, metalness: 0, depthWrite: false,
  }));
  m.position.y = (SEA - b.base) * exag - depth / 2 - 0.05;
  m.renderOrder = 2;
  return m;
}

/** Look at the middle from the south-east, high enough to read the relief. */
function frame(camera: THREE.PerspectiveCamera, controls: OrbitControls, t: Terrain, b: Built) {
  const span = (t.n - 1) * t.step;
  const mid = (heightAt(b, b.cx, b.cz) - b.base) * b.exag;
  controls.target.set(0, Math.max(mid, 0), 0);
  // Far enough back that the whole block fits, seen from the south-east.
  camera.position.set(span * 0.75, Math.max(mid, 0) + span * 0.95, span * 1.15);
  camera.lookAt(controls.target);
  controls.update();
}
