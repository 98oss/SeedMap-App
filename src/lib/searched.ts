import L from "leaflet";

/**
 * Chunks the player has ticked off as searched, kept as one 32×32-bit mask per
 * region (32×32 chunks, the same grid as Minecraft's region files). A whole
 * region costs 128 bytes, so even huge searched areas stay small in storage.
 */
export class SearchedAreas {
  private regions = new Map<string, Uint8Array>();
  private masks = new Map<string, HTMLCanvasElement>();
  count = 0;

  static parse(raw: unknown): SearchedAreas {
    const s = new SearchedAreas();
    if (!raw || typeof raw !== "object") return s;
    for (const [key, b64] of Object.entries(raw as Record<string, unknown>)) {
      if (typeof b64 !== "string" || !/^-?\d+,-?\d+$/.test(key)) continue;
      try {
        const bin = atob(b64);
        if (bin.length !== 128) continue;
        const bits = Uint8Array.from(bin, (c) => c.charCodeAt(0));
        const n = popcount(bits);
        if (n === 0) continue;
        s.regions.set(key, bits);
        s.count += n;
      } catch {
        /* skip a damaged entry, keep the rest */
      }
    }
    return s;
  }

  serialize(): Record<string, string> {
    const out: Record<string, string> = {};
    for (const [key, bits] of this.regions) out[key] = btoa(String.fromCharCode(...bits));
    return out;
  }

  has(cx: number, cz: number): boolean {
    const bits = this.regions.get(`${cx >> 5},${cz >> 5}`);
    if (!bits) return false;
    const i = ((cz & 31) << 5) | (cx & 31);
    return ((bits[i >> 3] >> (i & 7)) & 1) === 1;
  }

  /** Returns true if the chunk changed. */
  set(cx: number, cz: number, on: boolean): boolean {
    const key = `${cx >> 5},${cz >> 5}`;
    let bits = this.regions.get(key);
    if (!bits) {
      if (!on) return false;
      bits = new Uint8Array(128);
      this.regions.set(key, bits);
    }
    const i = ((cz & 31) << 5) | (cx & 31);
    const mask = 1 << (i & 7);
    const was = (bits[i >> 3] & mask) !== 0;
    if (was === on) return false;
    bits[i >> 3] ^= mask;
    this.count += on ? 1 : -1;
    this.masks.delete(key);
    if (!on && bits.every((b) => b === 0)) this.regions.delete(key);
    return true;
  }

  /** Every searched chunk, as [cx, cz] pairs. */
  all(): [number, number][] {
    const out: [number, number][] = [];
    for (const [key, bits] of this.regions) {
      const [rx, rz] = key.split(",").map(Number);
      for (let i = 0; i < 1024; i++) if ((bits[i >> 3] >> (i & 7)) & 1) out.push([rx * 32 + (i & 31), rz * 32 + (i >> 5)]);
    }
    return out;
  }

  /** Regions holding at least one searched chunk, with a 32×32 px mask (one pixel per chunk). */
  *regionMasks(): Generator<[number, number, HTMLCanvasElement]> {
    for (const [key, bits] of this.regions) {
      let c = this.masks.get(key);
      if (!c) {
        c = document.createElement("canvas");
        c.width = c.height = 32;
        const ctx = c.getContext("2d")!;
        const img = ctx.createImageData(32, 32);
        for (let i = 0; i < 1024; i++) if ((bits[i >> 3] >> (i & 7)) & 1) img.data[i * 4 + 3] = 255;
        ctx.putImageData(img, 0, 0);
        this.masks.set(key, c);
      }
      const [rx, rz] = key.split(",").map(Number);
      yield [rx, rz, c];
    }
  }
}

function popcount(bits: Uint8Array) {
  let n = 0;
  for (let b of bits) for (; b; b &= b - 1) n++;
  return n;
}

/** Brush sizes in blocks; cells snap to a grid of the same size. */
export const BRUSHES = {
  chunk: { blocks: 16, label: "Chunk", title: "One chunk, 16 × 16 blocks" },
  area: { blocks: 128, label: "8 × 8", title: "8 × 8 chunks, 128 × 128 blocks" },
  region: { blocks: 512, label: "Region", title: "A region, 32 × 32 chunks or 512 × 512 blocks" },
} as const;
export type Brush = keyof typeof BRUSHES;

const EDGE_MIN_ZOOM = -2;

/**
 * Canvas tile layer that hatches searched chunks, like crossing an area off a paper map.
 * Tiles are drawn in the browser straight from the masks, so painting shows instantly.
 */
export function searchedLayer(store: () => SearchedAreas) {
  const Layer = L.GridLayer.extend({
    createTile(coords: L.Coords) {
      const c = document.createElement("canvas");
      draw(c, coords, store());
      return c;
    },
  });
  const layer = new (Layer as unknown as new (o: L.GridLayerOptions) => L.GridLayer)({ tileSize: 256, minZoom: -8, maxZoom: 4, noWrap: true, zIndex: 4, updateWhenZooming: false });

  /** Redraw the loaded tiles that overlap a block rectangle, or all of them. */
  function refresh(area?: { x0: number; z0: number; x1: number; z1: number }) {
    const tiles = (layer as unknown as { _tiles: Record<string, { el: HTMLCanvasElement; coords: L.Coords }> })._tiles ?? {};
    for (const { el, coords } of Object.values(tiles)) {
      if (area) {
        const span = 256 / 2 ** coords.z;
        const tx = coords.x * span, tz = coords.y * span;
        if (tx >= area.x1 || tx + span <= area.x0 || tz >= area.z1 || tz + span <= area.z0) continue;
      }
      draw(el, coords, store());
    }
  }
  return { layer, refresh };
}

function draw(c: HTMLCanvasElement, coords: L.Coords, s: SearchedAreas) {
  const dpr = window.devicePixelRatio || 1;
  const size = Math.round(256 * dpr);
  if (c.width !== size) c.width = c.height = size;
  const ctx = c.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, 256, 256);
  if (s.count === 0) return;

  const scale = 2 ** coords.z; // pixels per block
  const span = 256 / scale;
  const bx0 = coords.x * span, bz0 = coords.y * span;
  const rSpan = 512 * scale;

  // 1. Searched chunks as an opaque mask, crisp at any zoom.
  ctx.imageSmoothingEnabled = false;
  const visible: [number, number][] = [];
  for (const [rx, rz, mask] of s.regionMasks()) {
    const px = (rx * 512 - bx0) * scale, pz = (rz * 512 - bz0) * scale;
    if (px >= 256 || pz >= 256 || px + rSpan <= 0 || pz + rSpan <= 0) continue;
    ctx.drawImage(mask, px, pz, rSpan, rSpan);
    visible.push([rx, rz]);
  }
  if (visible.length === 0) return;

  // 2. Fill the mask with the hatch.
  ctx.globalCompositeOperation = "source-in";
  ctx.fillStyle = hatch(ctx, dpr);
  ctx.fillRect(0, 0, 256, 256);
  ctx.globalCompositeOperation = "source-over";

  // 3. Outline the searched area once chunks are big enough to see.
  if (coords.z < EDGE_MIN_ZOOM) return;
  const cs = 16 * scale;
  const cx0 = Math.floor(bx0 / 16), cz0 = Math.floor(bz0 / 16);
  const cx1 = Math.ceil((bx0 + span) / 16), cz1 = Math.ceil((bz0 + span) / 16);
  ctx.beginPath();
  for (const [rx, rz] of visible) {
    for (let cz = Math.max(cz0, rz * 32); cz < Math.min(cz1, rz * 32 + 32); cz++) {
      for (let cx = Math.max(cx0, rx * 32); cx < Math.min(cx1, rx * 32 + 32); cx++) {
        if (!s.has(cx, cz)) continue;
        const x = (cx * 16 - bx0) * scale, z = (cz * 16 - bz0) * scale;
        if (!s.has(cx, cz - 1)) { ctx.moveTo(x, z); ctx.lineTo(x + cs, z); }
        if (!s.has(cx, cz + 1)) { ctx.moveTo(x, z + cs); ctx.lineTo(x + cs, z + cs); }
        if (!s.has(cx - 1, cz)) { ctx.moveTo(x, z); ctx.lineTo(x, z + cs); }
        if (!s.has(cx + 1, cz)) { ctx.moveTo(x + cs, z); ctx.lineTo(x + cs, z + cs); }
      }
    }
  }
  ctx.strokeStyle = "rgba(231, 226, 214, 0.85)";
  ctx.lineWidth = 1.5;
  ctx.stroke();
}

/** Darkened diagonal hatch, 8 px repeat, so the pattern lines up across tiles. */
function hatch(ctx: CanvasRenderingContext2D, dpr: number) {
  const n = Math.max(8, Math.round(8 * dpr));
  const src = document.createElement("canvas");
  src.width = src.height = n;
  const p = src.getContext("2d")!;
  p.fillStyle = "rgba(16, 18, 22, 0.45)";
  p.fillRect(0, 0, n, n);
  p.strokeStyle = "rgba(231, 226, 214, 0.55)";
  p.lineWidth = Math.max(1, 1.25 * dpr);
  p.beginPath();
  for (const o of [-n, 0, n]) {
    p.moveTo(o, n);
    p.lineTo(o + n, 0);
  }
  p.stroke();
  const pattern = ctx.createPattern(src, "repeat")!;
  pattern.setTransform(new DOMMatrix().scale(8 / n));
  return pattern;
}
