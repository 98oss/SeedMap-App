import { Fragment, useEffect, useState, type ReactNode } from "react";
import { Copy, Dices, ImageDown, Lock, SquareCheckBig } from "lucide-react";
import type { Dim, StructureKind, StructureTypeInfo, VersionInfo } from "../lib/api";
import { MarkerSwatch } from "../lib/structures";
import { Field, Section, Segmented, Toggle } from "./controls";
import type { LayerStatus } from "./MapView";
import type { Settings, YMode } from "../App";

interface Props {
  /** The saved-world section, placed under the seed. */
  savedWorld: ReactNode;
  settings: Settings;
  update(patch: Partial<Settings>): void;
  versions: VersionInfo[];
  structureTypes: StructureTypeInfo[];
  status: LayerStatus;
  recent: string[];
  applySeedText(text: string): void;
  randomSeed(): void;
  exportView(): void;
  startMarking(): void;
  exporting: boolean;
  notify(msg: string): void;
}

const DIMS: { value: Dim; label: string }[] = [
  { value: "overworld", label: "Overworld" },
  { value: "nether", label: "Nether" },
  { value: "end", label: "End" },
];

const Y_MODES: { value: YMode; label: string }[] = [
  { value: "surface", label: "Surface" },
  { value: "sea", label: "Y 63" },
  { value: "deep", label: "Caves" },
];

/** Locked slot for The Sift, Minecraft's announced fourth dimension. */
function SiftTeaser() {
  const [open, setOpen] = useState(false);
  return (
    <div className="sift -mt-1">
      <button type="button" aria-expanded={open} aria-controls="sift-info" onClick={() => setOpen(!open)}>
        <span className="sift-swatch" aria-hidden />
        <span className="flex-1 text-left">The Sift</span>
        <span className="text-[12px] font-normal text-ash">Coming 2027</span>
        <Lock size={13} aria-hidden />
      </button>
      {open && (
        <p id="sift-info" className="px-3 pb-3 text-[12px] leading-relaxed text-ash">
          Minecraft's fourth dimension, announced by Mojang for Java Edition in 2027. SeedMap will map it once it's in the game.
        </p>
      )}
    </div>
  );
}

export function WorldPanel(p: Props) {
  const { settings: s, update } = p;
  const [draft, setDraft] = useState(s.seedText);
  useEffect(() => setDraft(s.seedText), [s.seedText]);

  const version = p.versions.find((v) => v.id === s.mc);
  const available = p.structureTypes.filter((t) => t.dim === s.dim);
  const isText = s.seedText.trim() !== "" && s.seedText.trim() !== s.seed;
  const size = draft.length <= 10 ? "text-[34px]" : draft.length <= 15 ? "text-[27px]" : "text-[22px]";

  const toggleLayer = (k: StructureKind, on: boolean) =>
    update({ layers: on ? [...new Set([...s.layers, k])] : s.layers.filter((x) => x !== k) });

  return (
    <>
      <div className="px-5 pb-4 pt-5">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            p.applySeedText(draft);
          }}
        >
          <label htmlFor="seed" className="text-[12px] text-ash">Seed</label>
          <input
            id="seed"
            className={`seed-title ${size} mt-0.5 w-full rounded-md bg-transparent text-bone outline-none placeholder:text-cobble focus-visible:bg-void/60`}
            value={draft}
            spellCheck={false}
            autoComplete="off"
            placeholder="Type a seed"
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => draft !== s.seedText && p.applySeedText(draft)}
          />
        </form>
        <p className="mt-1 min-h-[18px] text-[12px] text-ash tnum">
          {isText ? `Text seed, same as ${s.seed}` : "Numbers or any text, as in the game"}
        </p>
        <div className="mt-3 flex gap-2">
          <button className="btn flex-1" onClick={p.randomSeed}>
            <Dices size={15} /> Random seed
          </button>
          <button
            className="btn"
            aria-label="Copy seed"
            title="Copy seed"
            onClick={() => navigator.clipboard.writeText(s.seed).then(() => p.notify("Seed copied"))}
          >
            <Copy size={15} />
          </button>
        </div>
        {p.recent.length > 1 && (
          <div className="mt-3 flex flex-wrap gap-x-3 gap-y-1 text-[12px]">
            <span className="text-ash">Recent</span>
            {p.recent
              .filter((r) => r !== s.seedText)
              .slice(0, 5)
              .map((r) => (
                <button key={r} className="max-w-[9rem] truncate text-bone/80 underline-offset-2 hover:text-bone hover:underline tnum" onClick={() => p.applySeedText(r)}>
                  {r}
                </button>
              ))}
          </div>
        )}
      </div>

      {p.savedWorld}

      <Section title="World">
        <div className="flex flex-col gap-3">
          <Field label="Java Edition version">
            <select className="field" value={s.mc} onChange={(e) => update({ mc: Number(e.target.value) })}>
              {p.versions.map((v) => (
                <option key={v.id} value={v.id}>{v.label ?? v.name}</option>
              ))}
            </select>
          </Field>
          <p className="-mt-1.5 text-[12px] text-ash">Each entry also covers the patch releases after it.</p>
          <Segmented label="Dimension" value={s.dim} options={DIMS} onChange={(dim) => update({ dim })} />
          <SiftTeaser />
          {s.dim === "overworld" && (
            <Toggle checked={s.largeBiomes} onChange={(largeBiomes) => update({ largeBiomes })} label="Large biomes" />
          )}
        </div>
      </Section>

      {s.dim === "overworld" && version?.noise_based && (
        <Section title="Biome layer">
          <div className="flex flex-col gap-2">
            <Segmented label="Height to sample biomes at" value={s.yMode} options={Y_MODES} onChange={(yMode) => update({ yMode })} />
            <Toggle checked={s.shading} onChange={(shading) => update({ shading })} label="Relief shading" hint="Shows mountains and valleys" />
          </div>
        </Section>
      )}

      {s.dim === "overworld" && (
        <Section title="Markers">
          <div className="-mx-2 flex flex-col">
            <Toggle leading={<MarkerSwatch kind="spawn" />} checked={s.spawn} onChange={(spawn) => update({ spawn })} label="World spawn" />
            <Toggle leading={<MarkerSwatch kind="stronghold" />} checked={s.strongholds} onChange={(strongholds) => update({ strongholds })} label="Strongholds" />
            <Toggle
              leading={<span className="h-[18px] w-[18px] flex-none rounded-[4px] border-2 border-[#40dc60] bg-[#40dc60]/40" />}
              checked={s.slime}
              onChange={(slime) => update({ slime })}
              label="Slime chunks"
            />
          </div>
        </Section>
      )}

      {s.dim === "end" && (
        <Section title="Markers">
          <div className="-mx-2 flex flex-col">
            <Toggle
              leading={<MarkerSwatch kind="gateway" />}
              checked={s.gateways}
              onChange={(gateways) => update({ gateways })}
              label="End gateways"
              hint="Numbered in the order they open, with a line to where each leads"
            />
          </div>
        </Section>
      )}

      <Section
        title="Structures"
        aside={
          available.length > 0 && (
            <span className="flex gap-3 text-[12px] text-ash">
              <button className="hover:text-bone" onClick={() => update({ layers: [...new Set([...s.layers, ...available.map((t) => t.kind)])] })}>Show all</button>
              <button className="hover:text-bone" onClick={() => update({ layers: s.layers.filter((k) => !available.some((t) => t.kind === k)) })}>Hide all</button>
            </span>
          )
        }
      >
        {available.length === 0 ? (
          <p className="text-[13px] text-ash">This version has no mapped structures in this dimension.</p>
        ) : (
          <div className="-mx-2 flex flex-col">
            {available.map((t) => (
              <Fragment key={t.kind}>
                <Toggle
                  leading={<MarkerSwatch kind={t.kind} />}
                  checked={s.layers.includes(t.kind)}
                  onChange={(on) => toggleLayer(t.kind, on)}
                  label={t.name}
                  hint={s.layers.includes(t.kind) && p.status[t.kind] === "zoom" ? "Zoom in to show" : undefined}
                />
                {t.kind === "end_city" && s.layers.includes("end_city") && (
                  <div className="pl-6">
                    <Toggle
                      leading={<MarkerSwatch kind="end_ship" />}
                      checked={s.endShipsOnly}
                      onChange={(endShipsOnly) => update({ endShipsOnly })}
                      label="Only cities with a ship"
                      hint="Cities with a ship have a gold ring"
                    />
                  </div>
                )}
              </Fragment>
            ))}
          </div>
        )}
      </Section>

      <Section title="Searched areas">
        <p className="mb-2 text-[13px] text-ash">Tick off chunks you've already checked in game. They're saved for this seed and dimension.</p>
        <div className="-mx-2 flex flex-col">
          <Toggle
            leading={<span className="sm-hatch h-[18px] w-[18px] flex-none rounded-[4px] border-2 border-bone/80" />}
            checked={s.searched}
            onChange={(searched) => update({ searched })}
            label="Show searched areas"
          />
        </div>
        <button className="btn mt-2 w-full" onClick={p.startMarking}>
          <SquareCheckBig size={15} /> Mark searched areas
        </button>
      </Section>

      <Section title="Export">
        <button className="btn w-full" onClick={p.exportView} disabled={p.exporting}>
          <ImageDown size={15} /> {p.exporting ? "Exporting…" : "Export view as PNG"}
        </button>
      </Section>
    </>
  );
}
