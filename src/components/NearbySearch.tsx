import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Grid3x3, LoaderCircle, Search, X } from "lucide-react";
import { api, fmt, type BiomeInfo, type Dim, type Found, type NearbyTarget, type Spawner, type StructureTypeInfo, type World } from "../lib/api";
import { MarkerSwatch } from "../lib/structures";
import { loadValue, save } from "../lib/persist";

interface Props {
  world: World;
  /** Height the map samples biomes at. */
  y: number;
  biomes: BiomeInfo[];
  structureTypes: StructureTypeInfo[];
  /** Where "near" is: the pin if there is one, else the middle of the map. */
  origin(): { x: number; z: number; pin: boolean } | null;
  goTo(x: number, z: number): void;
}

type Group = "Spawner" | "Biome" | "Structure";

/** The last search in a world, kept between sessions. */
interface Remembered {
  id: string;
  from: { x: number; z: number; pin: boolean };
  results: Found[];
}

interface Option {
  id: string;
  label: string;
  group: Group;
  target: NearbyTarget;
  swatch: ReactNode;
  /** Extra words it answers to. */
  keywords: string;
  /** Shown under the results: where exactly to look. */
  note?: string;
}

const SPAWNERS: { spawner: Spawner; label: string; dim: Dim; color: string; keywords: string; note: string; needs?: string }[] = [
  {
    spawner: "blaze", label: "Blaze spawner", dim: "nether", color: "#e8a33a", keywords: "blaze rod fortress nether",
    note: "In Nether Fortress bridge rooms, within a few blocks of these spots.", needs: "fortress",
  },
  {
    spawner: "silverfish", label: "Silverfish spawner", dim: "overworld", color: "#9aa3ad", keywords: "stronghold end portal room",
    note: "On the stairs of each Stronghold's portal room, deep underground.",
  },
  {
    spawner: "cave_spider", label: "Cave spider spawner", dim: "overworld", color: "#2f7d75", keywords: "mineshaft string cobweb",
    note: "Somewhere in a Mineshaft corridor near these spots; look for thick cobwebs. Height varies.",
  },
  {
    spawner: "trial", label: "Trial spawner", dim: "overworld", color: "#c87533", keywords: "trial chambers breeze",
    note: "Inside Trial Chambers, around Y −40 to −20.", needs: "trial_chambers",
  },
];

const DUNGEON = /dungeon|zombie|skeleton|^spider|\bspider spawner|monster/;

const DIRS = ["east", "south-east", "south", "south-west", "west", "north-west", "north", "north-east"];
/** Compass direction from (ox, oz) to (x, z); Minecraft Z grows south. */
function direction(ox: number, oz: number, x: number, z: number) {
  if (Math.abs(x - ox) + Math.abs(z - oz) < 8) return "here";
  const a = Math.atan2(z - oz, x - ox);
  return DIRS[((Math.round(a / (Math.PI / 4)) % 8) + 8) % 8];
}

const spawnerSwatch = (color: string) => (
  <span className="sm-swatch" style={{ ["--c" as string]: color }}>
    <Grid3x3 size={11} strokeWidth={2.6} color="#fff" />
  </span>
);

export function NearbySearch(p: Props) {
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [chosen, setChosen] = useState<Option | null>(null);
  const [from, setFrom] = useState<{ x: number; z: number; pin: boolean } | null>(null);
  const [results, setResults] = useState<Found[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const seq = useRef(0);
  const input = useRef<HTMLInputElement>(null);
  const dim = p.world.dim;

  const options = useMemo<Option[]>(() => {
    const dimId = dim === "overworld" ? 0 : dim === "nether" ? -1 : 1;
    const has = (k: string) => p.structureTypes.some((t) => t.kind === k);
    const spawners = SPAWNERS.filter((s) => s.dim === dim && (!s.needs || has(s.needs))).map<Option>((s) => ({
      id: `spawner:${s.spawner}`, label: s.label, group: "Spawner", target: { type: "spawner", spawner: s.spawner },
      swatch: spawnerSwatch(s.color), keywords: `spawner ${s.keywords}`, note: s.note,
    }));
    const biomes = p.biomes
      .filter((b) => b.dimension === dimId)
      .sort((a, b) => a.name.localeCompare(b.name))
      .map<Option>((b) => ({
        id: `biome:${b.id}`, label: b.name, group: "Biome", target: { type: "biome", id: b.id }, keywords: `biome ${b.key.replace(/_/g, " ")}`,
        swatch: <span className="h-[14px] w-[14px] flex-none rounded-[3px] ring-1 ring-black/40" style={{ background: `rgb(${b.color.join(",")})` }} />,
      }));
    const structures = p.structureTypes
      .filter((t) => t.dim === dim)
      .map<Option>((t) => ({
        id: `structure:${t.kind}`, label: t.name, group: "Structure", target: { type: "structure", kind: t.kind },
        swatch: <MarkerSwatch kind={t.kind} />, keywords: `structure ${t.kind.replace(/_/g, " ")}`,
      }));
    if (dim === "overworld") {
      structures.push({
        id: "stronghold", label: "Stronghold", group: "Structure", target: { type: "stronghold" },
        swatch: <MarkerSwatch kind="stronghold" />, keywords: "structure end portal eye",
      });
    }
    return [...spawners, ...biomes, ...structures];
  }, [p.biomes, p.structureTypes, dim]);

  const q = query.trim().toLowerCase();
  const matches = useMemo(() => {
    if (!q) return options.filter((o) => o.group === "Spawner");
    const words = q.split(/\s+/);
    const hit = options.filter((o) => {
      const text = `${o.label} ${o.keywords}`.toLowerCase();
      return words.every((w) => text.includes(w));
    });
    // Names that start with the query first.
    return hit.sort((a, b) => Number(!a.label.toLowerCase().startsWith(q)) - Number(!b.label.toLowerCase().startsWith(q))).slice(0, 9);
  }, [options, q]);
  const dungeonNote = DUNGEON.test(q);

  // Each world (seed, dimension, version) remembers its last search; switching
  // brings that one back, once the biome and structure lists have loaded.
  const worldKey = `${p.world.mc}/${p.world.largeBiomes}/${p.world.dim}/${p.world.seed}`;
  const memoryKey = `nearby:${worldKey}`;
  const pending = useRef<Remembered | null>(null);
  useEffect(() => {
    seq.current++;
    setChosen(null);
    setResults(null);
    setError(null);
    setBusy(false);
    setQuery("");
    pending.current = loadValue<Remembered | null>(memoryKey, null);
  }, [worldKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const r = pending.current;
    const o = r && options.find((x) => x.id === r.id);
    if (!r || !o) return;
    pending.current = null;
    setChosen(o);
    setQuery(o.label);
    setFrom(r.from);
    setResults(r.results);
  }, [options, worldKey]);

  // Ctrl+K focuses the search.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "k") {
        e.preventDefault();
        input.current?.focus();
        input.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  function run(o: Option) {
    const at = p.origin();
    if (!at) return;
    const n = ++seq.current;
    setChosen(o);
    setQuery(o.label);
    setOpen(false);
    setFrom(at);
    setResults(null);
    setError(null);
    setBusy(true);
    api.findNearby(p.world, o.target, Math.round(at.x), Math.round(at.z), p.y).then(
      (r) => {
        if (n !== seq.current) return;
        setResults(r);
        setBusy(false);
        save(memoryKey, { id: o.id, from: at, results: r } satisfies Remembered);
      },
      (e) => {
        if (n !== seq.current || String(e) === "cancelled") return;
        setError(String(e));
        setBusy(false);
      },
    );
  }

  function clear() {
    seq.current++;
    save(memoryKey, null);
    api.cancelNearby();
    setChosen(null);
    setResults(null);
    setError(null);
    setBusy(false);
    setQuery("");
    input.current?.focus();
  }

  const showList = open && (matches.length > 0 || dungeonNote);

  return (
    <div className="absolute left-4 top-4 z-[520] w-[min(300px,calc(100%-340px))] min-w-[220px]">
      <div className="flex items-center gap-2 rounded-[10px] border border-stone bg-deepslate/95 py-1 pl-2.5 pr-1 shadow-lg shadow-black/30 backdrop-blur focus-within:border-lapis">
        {busy ? <LoaderCircle size={15} className="flex-none animate-spin text-ash" aria-hidden /> : <Search size={15} className="flex-none text-ash" aria-hidden />}
        <input
          ref={input}
          id="nearby-search"
          role="combobox"
          aria-expanded={showList}
          aria-controls="nearby-options"
          aria-autocomplete="list"
          aria-activedescendant={showList && matches[active] ? `nearby-${matches[active].id}` : undefined}
          aria-label="Find nearby biomes, spawners and structures"
          className="min-w-0 flex-1 bg-transparent py-1 text-sm outline-none placeholder:text-ash/70"
          placeholder="Find a biome or spawner nearby"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setOpen(true);
            setActive(0);
          }}
          onFocus={() => setOpen(true)}
          onBlur={() => setTimeout(() => setOpen(false), 120)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setOpen(true);
              setActive((a) => Math.min(a + 1, matches.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter") {
              const o = matches[active] ?? (chosen?.label === query ? chosen : undefined);
              if (o) run(o);
            } else if (e.key === "Escape") {
              if (open) setOpen(false);
              else clear();
            }
          }}
        />
        {(query || chosen) && (
          <button className="grid h-7 w-7 flex-none place-items-center rounded-md text-ash hover:bg-stone hover:text-bone" aria-label="Clear the search" onClick={clear}>
            <X size={14} />
          </button>
        )}
      </div>

      {showList && (
        <div id="nearby-options" role="listbox" aria-label="Matches" className="mt-1.5 overflow-hidden rounded-[10px] border border-stone bg-deepslate py-1 shadow-xl shadow-black/40">
          {!q && <p className="px-3 pb-1 pt-1.5 text-[12px] text-ash">Type a biome or structure, or pick a spawner.</p>}
          {matches.map((o, i) => (
            <div
              key={o.id}
              id={`nearby-${o.id}`}
              role="option"
              aria-selected={i === active}
              className={`flex cursor-pointer items-center gap-2.5 px-3 py-1.5 text-sm ${i === active ? "bg-stone" : "hover:bg-slab"}`}
              onMouseDown={(e) => e.preventDefault()}
              onMouseEnter={() => setActive(i)}
              onClick={() => run(o)}
            >
              {o.swatch}
              <span className="min-w-0 flex-1 truncate">{o.label}</span>
              <span className="text-[12px] text-ash">{o.group}</span>
            </div>
          ))}
          {dungeonNote && (
            <p className="border-t border-stone px-3 py-2 text-[12px] leading-snug text-ash">
              Dungeon spawners (zombie, skeleton, spider) can't be found from the seed: whether a dungeon forms depends on the caves around it.
            </p>
          )}
        </div>
      )}

      {chosen && !open && (
        <div className="mt-1.5 rounded-[10px] border border-stone bg-deepslate/95 p-3 text-sm shadow-lg shadow-black/30 backdrop-blur" aria-live="polite">
          <div className="flex items-center gap-2">
            {chosen.swatch}
            <span className="min-w-0 flex-1 truncate font-semibold">{chosen.label}</span>
          </div>
          {from && (
            <p className="tnum mt-0.5 text-[12px] text-ash">
              Nearest to {from.pin ? "the pin" : "the middle of the map"} at {fmt.format(from.x)}, {fmt.format(from.z)}
            </p>
          )}
          {busy && <p className="mt-2 text-[13px] text-ash">Searching…</p>}
          {error && <p className="mt-2 text-[13px] text-redstone">Couldn't search: {error}</p>}
          {results && results.length === 0 && (
            <p className="mt-2 text-[13px] text-ash">
              {chosen.group === "Biome"
                ? `None within ${fmt.format(8192)} blocks. Try searching from somewhere else.`
                : "None found nearby in this version. Try searching from somewhere else."}
            </p>
          )}
          {results && results.length > 0 && from && (
            <ol className="-mx-1.5 mt-2 flex flex-col">
              {results.map((r, i) => (
                <li key={`${r.x},${r.z}`}>
                  <button
                    className="tnum flex w-full items-baseline gap-2 rounded-md px-1.5 py-1 text-left hover:bg-slab"
                    title="Drop the pin here"
                    onClick={() => p.goTo(r.x, r.z)}
                  >
                    <span className="w-3 flex-none text-[12px] text-ash">{i + 1}</span>
                    <span className="flex-1">
                      {fmt.format(r.distance)} blocks <span className="text-ash">{direction(from.x, from.z, r.x, r.z)}</span>
                    </span>
                    <span className="text-[12px] text-ash">{fmt.format(r.x)}, {fmt.format(r.z)}</span>
                  </button>
                </li>
              ))}
            </ol>
          )}
          {results && results.length > 0 && chosen.note && <p className="mt-2 text-[12px] leading-snug text-ash">{chosen.note}</p>}
        </div>
      )}
    </div>
  );
}
