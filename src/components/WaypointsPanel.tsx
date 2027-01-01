import { useEffect, useRef, useState } from "react";
import { Copy, Eye, EyeOff, Home, Pencil, Plus, Trash2 } from "lucide-react";
import { fmt, type Dim } from "../lib/api";
import { DIM_NAMES, WAYPOINT_COLORS, tpCommand, type Waypoint, type WaypointStore } from "../lib/waypoints";
import { Field, Section, Segmented, Toggle } from "./controls";

interface Props {
  store: WaypointStore;
  dim: Dim;
  show: boolean;
  setShow(v: boolean): void;
  editing: string | null;
  setEditing(id: string | null): void;
  /** Add one at the pin, or the middle of the map when there's no pin. */
  addHere(): void;
  goTo(w: Waypoint): void;
  notify(msg: string): void;
}

const DIMS = (Object.keys(DIM_NAMES) as Dim[]).map((d) => ({ value: d, label: DIM_NAMES[d] }));

export function WaypointsPanel(p: Props) {
  const [filter, setFilter] = useState("");
  const q = filter.trim().toLowerCase();
  const shown = p.store.list
    .filter((w) => !q || w.name.toLowerCase().includes(q))
    .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
  const here = shown.filter((w) => w.dim === p.dim);
  const elsewhere = shown.filter((w) => w.dim !== p.dim);
  const anyHidden = here.some((w) => !w.visible);

  const row = (w: Waypoint) =>
    p.editing === w.id ? (
      <Editor key={w.id} w={w} store={p.store} done={() => p.setEditing(null)} notify={p.notify} />
    ) : (
      <div key={w.id} className="group flex items-center gap-1 rounded-lg py-1 pl-2 pr-1 hover:bg-slab">
        <span className="sm-wp-swatch" style={{ ["--c" as string]: w.color }} aria-hidden />
        <button
          className={`min-w-0 flex-1 rounded-md px-1.5 py-0.5 text-left ${w.visible ? "" : "opacity-50"}`}
          title={w.dim === p.dim ? "Show on the map" : `Switch to the ${DIM_NAMES[w.dim]} and show it`}
          onClick={() => p.goTo(w)}
        >
          <span className="flex items-center gap-1.5 text-[14px]">
            <span className="truncate">{w.name}</span>
            {w.home && <Home size={13} className="flex-none text-glow" aria-label="Home" />}
          </span>
          <span className="tnum block text-[12px] text-ash">
            {fmt.format(w.x)}{w.y !== null ? `, ${fmt.format(w.y)}` : ""}, {fmt.format(w.z)}
            {w.dim !== p.dim && <span className="ml-2">in the {DIM_NAMES[w.dim]}</span>}
          </span>
        </button>
        <IconButton label={w.visible ? "Hide on the map" : "Show on the map"} onClick={() => p.store.update(w.id, { visible: !w.visible })}>
          {w.visible ? <Eye size={15} /> : <EyeOff size={15} />}
        </IconButton>
        <IconButton label="Edit waypoint" onClick={() => p.setEditing(w.id)}>
          <Pencil size={15} />
        </IconButton>
      </div>
    );

  return (
    <>
      <div className="px-5 pb-4 pt-5">
        <h1 className="text-[26px] font-bold leading-tight">Waypoints</h1>
        <p className="mt-1 text-[13px] text-ash">
          Places you want to find again, saved for this seed. Right-click the map, or use Waypoint on the pin, to add one.
        </p>
        <button className="btn btn-primary mt-3 w-full" onClick={p.addHere}>
          <Plus size={15} /> Add waypoint
        </button>
        <div className="-mx-2 mt-2">
          <Toggle checked={p.show} onChange={p.setShow} label="Show waypoints on the map" />
        </div>
        {p.store.list.length > 6 && (
          <input className="field mt-2 w-full" placeholder="Filter by name" aria-label="Filter waypoints" value={filter} onChange={(e) => setFilter(e.target.value)} />
        )}
      </div>

      <Section
        title={`In the ${DIM_NAMES[p.dim]}`}
        aside={here.length > 1 && (
          <button className="text-[12px] text-ash hover:text-bone" onClick={() => p.store.setAllVisible(p.dim, anyHidden)}>
            {anyHidden ? "Show all" : "Hide all"}
          </button>
        )}
      >
        {here.length === 0 ? (
          <p className="text-[13px] text-ash">{q ? "No waypoints here match that name." : `No waypoints in the ${DIM_NAMES[p.dim]} yet.`}</p>
        ) : (
          <div className="-mx-2 flex flex-col gap-0.5">{here.map(row)}</div>
        )}
      </Section>

      {elsewhere.length > 0 && (
        <Section title="Other dimensions">
          <div className="-mx-2 flex flex-col gap-0.5">{elsewhere.map(row)}</div>
        </Section>
      )}
    </>
  );
}

function IconButton({ label, onClick, children }: { label: string; onClick(): void; children: React.ReactNode }) {
  return (
    <button className="grid h-8 w-8 flex-none place-items-center rounded-md text-ash hover:bg-stone hover:text-bone" aria-label={label} title={label} onClick={onClick}>
      {children}
    </button>
  );
}

/** Edits apply as you type, so Done just closes it. */
function Editor({ w, store, done, notify }: { w: Waypoint; store: WaypointStore; done(): void; notify(msg: string): void }) {
  const name = useRef<HTMLInputElement>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  useEffect(() => {
    name.current?.focus();
    name.current?.select();
  }, []);
  const set = (patch: Partial<Waypoint>) => store.update(w.id, patch);

  return (
    <div
      className="mx-0 my-1 flex flex-col gap-3 rounded-[10px] border border-stone bg-void/50 p-3"
      onKeyDown={(e) => {
        if (e.key === "Escape" || (e.key === "Enter" && e.target instanceof HTMLInputElement)) done();
      }}
    >
      <Field label="Name">
        <input ref={name} className="field" value={w.name} onChange={(e) => set({ name: e.target.value })} onBlur={() => !w.name.trim() && set({ name: "Waypoint" })} />
      </Field>
      <div className="grid grid-cols-3 gap-2">
        <CoordField label="X" value={w.x} onChange={(x) => x !== null && set({ x })} />
        <CoordField label="Y" value={w.y} placeholder="Any" onChange={(y) => set({ y })} optional />
        <CoordField label="Z" value={w.z} onChange={(z) => z !== null && set({ z })} />
      </div>
      <div role="radiogroup" aria-label="Colour" className="flex flex-wrap gap-1.5">
        {WAYPOINT_COLORS.map((c) => (
          <button
            key={c}
            role="radio"
            aria-checked={w.color === c}
            aria-label={`Colour ${c}`}
            className="sm-wp-pick"
            style={{ ["--c" as string]: c }}
            onClick={() => set({ color: c })}
          />
        ))}
      </div>
      <Segmented<Dim> label="Dimension" value={w.dim} onChange={(dim) => set({ dim })} options={DIMS} />
      <div className="-mx-2">
        <Toggle
          checked={!!w.home}
          onChange={(on) => store.setHome(on ? w.id : null)}
          label="Home"
          hint="The map opens here when this seed loads"
        />
      </div>
      <div className="flex items-center gap-2">
        <button
          className={`btn py-1 text-[13px] ${confirmDelete ? "btn-danger" : ""}`}
          onClick={() => (confirmDelete ? store.remove(w.id) : setConfirmDelete(true))}
          onBlur={() => setConfirmDelete(false)}
        >
          <Trash2 size={14} /> {confirmDelete ? "Delete it?" : "Delete"}
        </button>
        <button
          className="btn py-1 text-[13px]"
          title={tpCommand(w)}
          onClick={() => navigator.clipboard.writeText(tpCommand(w)).then(() => notify(`Copied ${tpCommand(w)}`), () => notify("Couldn't copy to the clipboard"))}
        >
          <Copy size={14} /> /tp
        </button>
        <div className="flex-1" />
        <button className="btn btn-primary py-1 text-[13px]" onClick={done}>Done</button>
      </div>
    </div>
  );
}

/** Text, not type=number, so typing "-" on the way to "-120" works. */
function CoordField({ label, value, onChange, placeholder, optional }: {
  label: string;
  value: number | null;
  onChange(v: number | null): void;
  placeholder?: string;
  optional?: boolean;
}) {
  const [draft, setDraft] = useState(value === null ? "" : String(value));
  useEffect(() => {
    setDraft((d) => (Number(d) === value && d.trim() !== "" ? d : value === null ? "" : String(value)));
  }, [value]);
  const bad = draft.trim() !== "" && !/^-?\d+$/.test(draft.trim());
  return (
    <Field label={label}>
      <input
        className={`field tnum ${bad ? "border-redstone" : ""}`}
        inputMode="numeric"
        placeholder={placeholder}
        value={draft}
        aria-invalid={bad}
        onChange={(e) => {
          const t = e.target.value;
          setDraft(t);
          if (/^-?\d+$/.test(t.trim())) onChange(Number(t.trim()));
          else if (optional && t.trim() === "") onChange(null);
        }}
      />
    </Field>
  );
}
