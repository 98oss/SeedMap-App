import type { LucideIcon } from "lucide-react";
import {
  BedDouble, Building, Building2, Castle, Columns3, Eye, Flag, FlaskConical, Footprints, Gem, HeartCrack, Home,
  KeyRound, Leaf, Orbit, Sailboat, Sparkle, Sparkles, Tent, Shield, Ship, Skull, Snowflake, Swords, Triangle, User, Waves, Zap,
} from "lucide-react";
import { renderToStaticMarkup } from "react-dom/server";
import type { StructureKind } from "./api";

export type MarkerKind = StructureKind | "end_ship" | "gateway" | "gateway_exit" | "stronghold" | "spawn" | "player" | "bed" | "death";

/** Colours follow each structure's in-game material so the map reads without a legend. */
export const MARKERS: Record<MarkerKind, { color: string; icon: LucideIcon; ink?: string; ring?: string }> = {
  village: { color: "#d9a441", icon: Home },
  desert_pyramid: { color: "#e3c77a", icon: Triangle, ink: "#3b2f12" },
  jungle_temple: { color: "#5fa052", icon: Leaf },
  swamp_hut: { color: "#6e8b4e", icon: FlaskConical },
  igloo: { color: "#a8dbec", icon: Snowflake, ink: "#163845" },
  outpost: { color: "#a0563e", icon: Swords },
  mansion: { color: "#8a5a3b", icon: Building2 },
  monument: { color: "#4db6ac", icon: Waves },
  ocean_ruin: { color: "#5c8fb8", icon: Columns3 },
  shipwreck: { color: "#7e6a55", icon: Ship },
  buried_treasure: { color: "#f2c94c", icon: Gem, ink: "#3b2f12" },
  ruined_portal: { color: "#8e5bd6", icon: Zap },
  ancient_city: { color: "#1f7f8c", icon: Skull },
  trail_ruins: { color: "#c0704f", icon: Footprints },
  trial_chambers: { color: "#c87533", icon: KeyRound },
  abandoned_camp: { color: "#9c7a54", icon: Tent },
  ruined_portal_nether: { color: "#8e5bd6", icon: Zap },
  fortress: { color: "#8c2f2f", icon: Castle },
  bastion: { color: "#5b5560", icon: Shield },
  end_city: { color: "#b48ac9", icon: Building },
  /** An End City with a ship, ringed in gold for the elytra. */
  end_ship: { color: "#c77fe0", icon: Sailboat, ring: "#f2b84b" },
  /** Gateways are black portal blocks with a magenta beam. */
  end_gateway: { color: "#3b3152", icon: Sparkle, ink: "#e9c9ff" },
  gateway: { color: "#2a2140", icon: Sparkles, ink: "#f0d6ff", ring: "#c48cff" },
  gateway_exit: { color: "#2a2140", icon: Orbit, ink: "#f0d6ff" },
  stronghold: { color: "#2fa58a", icon: Eye },
  spawn: { color: "#f2b84b", icon: Flag, ink: "#2b1f05" },
  player: { color: "#e7e2d6", icon: User, ink: "#22262c" },
  bed: { color: "#b8433d", icon: BedDouble },
  death: { color: "#4a505a", icon: HeartCrack, ink: "#e7e2d6" },
};

const htmlCache = new Map<MarkerKind, string>();

/** With a `label` (a gateway's number), the marker shows it in place of the icon. */
export function markerHtml(kind: MarkerKind, label?: string): string {
  if (label !== undefined) {
    const m = MARKERS[kind];
    const ring = m.ring ? `;--ring:${m.ring}` : "";
    const text = label.replace(/[&<>"]/g, "");
    return `<div class="sm-marker sm-marker-num${m.ring ? " sm-marker-ring" : ""}" style="--c:${m.color};--ink:${m.ink ?? "#fff"}${ring}">${text}</div>`;
  }
  let html = htmlCache.get(kind);
  if (!html) {
    const m = MARKERS[kind];
    const Icon = m.icon;
    const svg = renderToStaticMarkup(<Icon size={13} strokeWidth={2.4} color={m.ink ?? "#fff"} />);
    const ring = m.ring ? `;--ring:${m.ring}` : "";
    html = `<div class="sm-marker${m.ring ? " sm-marker-ring" : ""}" style="--c:${m.color}${ring}">${svg}</div>`;
    htmlCache.set(kind, html);
  }
  return html;
}

export function MarkerSwatch({ kind }: { kind: MarkerKind }) {
  const m = MARKERS[kind];
  const Icon = m.icon;
  return (
    <span className={`sm-swatch${m.ring ? " sm-swatch-ring" : ""}`} style={{ ["--c" as string]: m.color, ["--ring" as string]: m.ring }}>
      <Icon size={11} strokeWidth={2.6} color={m.ink ?? "#fff"} />
    </span>
  );
}

