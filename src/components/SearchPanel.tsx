import { useMemo, useRef, useState } from "react";
import { Copy, LocateFixed, MapPin, Play, Plus, Square, X } from "lucide-react";
import { api, fmt, type BiomeInfo, type Criterion, type SearchEvent, type StructureKind, type StructureTypeInfo } from "../lib/api";
import { MarkerSwatch } from "../lib/structures";
import { Field, Section, Segmented } from "./controls";

type ModeKind = "random" | "sequential" | "list";

interface Props {
  mc: number;
  versionName: string;
  largeBiomes: boolean;
  structureTypes: StructureTypeInfo[];
  biomes: BiomeInfo[];
  mapCenter(): { x: number; z: number };
  openSeed(seed: string): void;
  notify(msg: string): void;
}

interface Progress { checked: number; found: number; seedsPerSec: number; done: boolean }

let nextId = 1;
type Row = Criterion & { id: number };

export function SearchPanel(p: Props) {
  const overworldBiomes = useMemo(
    () => p.biomes.filter((b) => b.dimension === 0).sort((a, b) => a.name.localeCompare(b.name)),
    [p.biomes],
  );
  const [rows, setRows] = useState<Row[]>(() => [
    { id: nextId++, type: "structure", kind: "village", x: 0, z: 0, radius: 300, count: 1 },
  ]);
  const [mode, setMode] = useState<ModeKind>("random");
  const [start, setStart] = useState("0");
  const [list, setList] = useState("");
  const [max, setMax] = useState(20);
  const [running, setRunning] = useState<number | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [results, setResults] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const runRef = useRef<number | null>(null);

  const kinds = p.structureTypes;
  const patch = (id: number, change: Partial<Criterion>) =>
    setRows((rs) => rs.map((r) => (r.id === id ? ({ ...r, ...change } as Row) : r)));

  function add(type: Criterion["type"]) {
    const firstBiome = overworldBiomes.find((b) => b.key === "mushroom_fields") ?? overworldBiomes[0];
    const row: Row =
      type === "structure"
        ? { id: nextId++, type, kind: (kinds[0]?.kind ?? "village") as StructureKind, x: 0, z: 0, radius: 500, count: 1 }
        : type === "biome"
          ? { id: nextId++, type, biome: firstBiome?.id ?? 0, x: 0, z: 0, radius: 500 }
          : { id: nextId++, type, biome: overworldBiomes.find((b) => b.key === "cherry_grove")?.id ?? firstBiome?.id ?? 0 };
    setRows((rs) => [...rs, row]);
  }

  async function startSearch() {
    setError(null);
    setResults([]);
    setProgress(null);
    const criteria: Criterion[] = rows.map(({ id: _id, ...c }) => c as Criterion);
    const seeds = list.split(/[\s,;]+/).filter(Boolean);
    if (mode === "list" && seeds.length === 0) {
      setError("Paste at least one seed to check.");
      return;
    }
    try {
      const id = await api.startSearch(
        {
          mc: p.mc,
          largeBiomes: p.largeBiomes,
          criteria,
          maxResults: max,
          mode: mode === "random" ? { type: "random" } : mode === "sequential" ? { type: "sequential", start } : { type: "list", seeds },
        },
        (e: SearchEvent) => {
          if (e.event === "result") setResults((r) => [...r, e.seed]);
          else if (e.event === "progress") {
            setProgress(e);
            if (e.done) {
              runRef.current = null;
              setRunning(null);
            }
          } else {
            setError(e.message);
            runRef.current = null;
            setRunning(null);
          }
        },
      );
      runRef.current = id;
      setRunning(id);
    } catch (e) {
      setError(String(e));
    }
  }

  function stop() {
    if (runRef.current != null) api.cancelSearch(runRef.current);
  }

  return (
    <>
      <div className="px-5 pb-4 pt-5">
        <h1 className="text-[26px] font-bold leading-tight">Find seeds</h1>
        <p className="mt-1 text-[13px] text-ash">
          Seeds for {p.versionName}{p.largeBiomes ? " with large biomes" : ""} that meet every condition. Distances are in blocks.
        </p>
      </div>

      <Section title="Conditions">
        <div className="flex flex-col gap-2.5">
          {rows.map((r) => (
            <div key={r.id} className="rounded-[10px] border border-stone bg-void/50 p-3">
              <div className="mb-2 flex items-center gap-2">
                {r.type === "structure" && <MarkerSwatch kind={r.kind} />}
                <span className="flex-1 text-[13px] font-medium">
                  {r.type === "structure" ? "Structure nearby" : r.type === "biome" ? "Biome nearby" : "Spawn in biome"}
                </span>
                <button className="rounded p-1 text-ash hover:bg-stone hover:text-bone" aria-label="Remove condition" onClick={() => setRows((rs) => rs.filter((x) => x.id !== r.id))}>
                  <X size={14} />
                </button>
              </div>

              {r.type === "structure" && (
                <div className="grid grid-cols-[1fr_4.5rem] gap-2">
                  <select className="field" aria-label="Structure" value={r.kind} onChange={(e) => patch(r.id, { kind: e.target.value as StructureKind })}>
                    {kinds.map((k) => <option key={k.kind} value={k.kind}>{k.name}</option>)}
                  </select>
                  <input className="field tnum" type="number" min={1} max={8} aria-label="At least this many" title="At least this many" value={r.count} onChange={(e) => patch(r.id, { count: Math.max(1, Number(e.target.value)) })} />
                </div>
              )}
              {(r.type === "biome" || r.type === "spawn_biome") && (
                <select className="field" aria-label="Biome" value={r.biome} onChange={(e) => patch(r.id, { biome: Number(e.target.value) })}>
                  {overworldBiomes.map((b) => <option key={b.id} value={b.id}>{b.name}</option>)}
                </select>
              )}
              {r.type !== "spawn_biome" && (
                <div className="mt-2 grid grid-cols-3 gap-2">
                  <Field label="Within">
                    <input className="field tnum" type="number" min={16} step={50} value={r.radius} onChange={(e) => patch(r.id, { radius: Math.max(16, Number(e.target.value)) })} />
                  </Field>
                  <Field label="of X">
                    <input className="field tnum" type="number" value={r.x} onChange={(e) => patch(r.id, { x: Number(e.target.value) })} />
                  </Field>
                  <Field label="Z">
                    <input className="field tnum" type="number" value={r.z} onChange={(e) => patch(r.id, { z: Number(e.target.value) })} />
                  </Field>
                  <button className="col-span-3 flex items-center gap-1.5 justify-self-start text-[12px] text-ash hover:text-bone" onClick={() => patch(r.id, p.mapCenter())}>
                    <LocateFixed size={13} /> Use map centre
                  </button>
                </div>
              )}
              {r.type === "structure" && r.count > 1 && (
                <p className="mt-1.5 text-[12px] text-ash">At least {r.count} within range</p>
              )}
            </div>
          ))}
          <div className="flex flex-wrap gap-2">
            <button className="btn py-1 text-[13px]" onClick={() => add("structure")}><Plus size={14} /> Structure</button>
            <button className="btn py-1 text-[13px]" onClick={() => add("biome")}><Plus size={14} /> Biome</button>
            <button className="btn py-1 text-[13px]" onClick={() => add("spawn_biome")}><Plus size={14} /> Spawn biome</button>
          </div>
        </div>
      </Section>

      <Section title="Seeds to check">
        <div className="flex flex-col gap-2.5">
          <Segmented<ModeKind>
            label="Seeds to check"
            value={mode}
            onChange={setMode}
            options={[
              { value: "random", label: "Random" },
              { value: "sequential", label: "Counting up" },
              { value: "list", label: "My list" },
            ]}
          />
          {mode === "sequential" && (
            <Field label="Start from seed">
              <input className="field tnum" value={start} onChange={(e) => setStart(e.target.value)} />
            </Field>
          )}
          {mode === "list" && (
            <textarea className="field h-24 resize-y tnum text-[13px]" placeholder="Paste seeds, one per line" value={list} onChange={(e) => setList(e.target.value)} />
          )}
          <Field label="Stop after this many matches">
            <input className="field tnum" type="number" min={1} max={10000} value={max} onChange={(e) => setMax(Math.max(1, Number(e.target.value)))} />
          </Field>
          {running == null ? (
            <button className="btn btn-primary mt-1" onClick={startSearch} disabled={rows.length === 0}>
              <Play size={15} /> Find seeds
            </button>
          ) : (
            <button className="btn btn-danger mt-1" onClick={stop}>
              <Square size={14} /> Stop
            </button>
          )}
          {error && <p className="text-[13px] text-redstone">{error}</p>}
          {progress && (
            <dl className="grid grid-cols-2 gap-2 text-[13px]">
              <div className="rounded-lg bg-void/60 px-3 py-2">
                <dt className="text-[12px] text-ash">Checked</dt>
                <dd className="tnum font-semibold">{fmt.format(progress.checked)}</dd>
              </div>
              <div className="rounded-lg bg-void/60 px-3 py-2">
                <dt className="text-[12px] text-ash">Per second</dt>
                <dd className="tnum font-semibold">{fmt.format(Math.round(progress.seedsPerSec))}</dd>
              </div>
            </dl>
          )}
        </div>
      </Section>

      <Section title="Matches" aside={results.length > 0 && <span className="text-[12px] text-ash tnum">{results.length}</span>}>
        {results.length === 0 ? (
          <p className="text-[13px] text-ash">
            {running != null ? "Searching. Matches appear here as they're found." : "Seeds that meet every condition appear here. Open one to see it on the map."}
          </p>
        ) : (
          <ul className="-mx-2 flex flex-col">
            {results.map((seed) => (
              <li key={seed} className="group flex items-center gap-1 rounded-lg px-2 py-1 hover:bg-slab">
                <span className="flex-1 truncate tnum text-[14px]">{seed}</span>
                <button className="rounded p-1.5 text-ash hover:bg-stone hover:text-bone" aria-label={`Copy ${seed}`} title="Copy seed" onClick={() => navigator.clipboard.writeText(seed).then(() => p.notify("Seed copied"))}>
                  <Copy size={14} />
                </button>
                <button className="btn py-1 text-[12px]" onClick={() => p.openSeed(seed)}>
                  <MapPin size={13} /> Open
                </button>
              </li>
            ))}
          </ul>
        )}
      </Section>
    </>
  );
}
