import type { ReactNode } from "react";

export function Toggle({ checked, onChange, label, hint, leading }: {
  checked: boolean;
  onChange(v: boolean): void;
  label: ReactNode;
  hint?: ReactNode;
  leading?: ReactNode;
}) {
  return (
    <label className="relative flex cursor-pointer items-center gap-2.5 rounded-lg px-2 py-1.5 hover:bg-slab">
      {leading}
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[14px]">{label}</span>
        {hint && <span className="block text-[12px] text-ash">{hint}</span>}
      </span>
      <input type="checkbox" className="peer sr-only" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span
        aria-hidden
        className="relative h-[18px] w-8 flex-none rounded-full bg-stone transition-colors peer-checked:bg-lapis peer-focus-visible:outline-2 peer-focus-visible:outline-lapis-hi after:absolute after:left-[3px] after:top-[3px] after:h-3 after:w-3 after:rounded-full after:bg-bone after:transition-transform peer-checked:after:translate-x-[14px]"
      />
    </label>
  );
}

export function Segmented<T extends string>({ value, options, onChange, label }: {
  value: T;
  options: { value: T; label: string; title?: string }[];
  onChange(v: T): void;
  label: string;
}) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.value} type="button" title={o.title} aria-pressed={o.value === value} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Section({ title, aside, children }: { title: string; aside?: ReactNode; children: ReactNode }) {
  return (
    <section className="border-t border-stone px-5 py-4">
      <div className="mb-2.5 flex items-baseline justify-between gap-2">
        <h2 className="text-[15px] font-semibold text-bone">{title}</h2>
        {aside}
      </div>
      {children}
    </section>
  );
}

export function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex min-w-0 flex-col gap-1">
      <span className="text-[12px] text-ash">{label}</span>
      {children}
    </label>
  );
}
