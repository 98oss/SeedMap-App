import { useState } from "react";
import { Download, RefreshCw, X } from "lucide-react";
import type { Update } from "@tauri-apps/plugin-updater";
import { formatBytes, type Updater, type UpdateState } from "../lib/updater";
import { Section, Toggle } from "./controls";

function foundUpdate(s: UpdateState): Update | undefined {
  return "update" in s ? s.update : undefined;
}

function Progress({ got, total }: { got: number; total?: number }) {
  const pct = total ? Math.min(100, (got / total) * 100) : undefined;
  return (
    <div className="mt-2">
      <div
        className="h-1.5 overflow-hidden rounded-full bg-void"
        role="progressbar"
        aria-label="Download progress"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct === undefined ? undefined : Math.round(pct)}
      >
        <div className={`h-full rounded-full bg-lapis ${pct === undefined ? "w-1/3 animate-pulse" : ""}`} style={pct === undefined ? undefined : { width: `${pct}%` }} />
      </div>
      <p className="mt-1 text-[12px] text-ash tnum">
        {total ? `${formatBytes(got)} of ${formatBytes(total)}` : formatBytes(got)}
      </p>
    </div>
  );
}

/** What happens to an update you've found, shared by the banner and About. */
function InstallStatus({ u }: { u: Updater }) {
  const s = u.state;
  if (s.kind === "downloading") {
    return <Progress got={s.got} total={s.total} />;
  }
  if (s.kind === "restarting") {
    return <p className="mt-2 text-[13px] text-ash">Installing. SeedMap will restart when it's done.</p>;
  }
  if (s.kind === "error" && s.update) {
    return (
      <>
        <p className="mt-2 text-[13px] text-redstone">{s.message}</p>
        <button className="btn btn-primary mt-2.5 w-full" onClick={u.install}>
          <Download size={15} /> Try again
        </button>
      </>
    );
  }
  return (
    <button className="btn btn-primary mt-2.5 w-full" onClick={u.install}>
      <Download size={15} /> Install and restart
    </button>
  );
}

/** Appears over the map when a newer release is found, until it's dismissed. */
export function UpdateBanner({ updater, showNotes }: { updater: Updater; showNotes(): void }) {
  const [dismissed, setDismissed] = useState<string | null>(null);
  const update = foundUpdate(updater.state);
  if (!update || dismissed === update.version) return null;
  const idle = updater.state.kind === "available";

  return (
    <div role="status" className="absolute left-4 top-[64px] z-[550] w-[290px] rounded-[12px] border border-stone bg-deepslate p-3.5 shadow-xl shadow-black/40">
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p className="font-semibold leading-snug">SeedMap {update.version} is available</p>
          <p className="text-[12px] text-ash">
            You have {update.currentVersion}.{" "}
            <button className="text-lapis-hi hover:underline" onClick={showNotes}>What's new</button>
          </p>
        </div>
        {idle && (
          <button aria-label="Remind me next time" title="Remind me next time" className="-mr-1 -mt-1 rounded-md p-1 text-ash hover:bg-slab hover:text-bone" onClick={() => setDismissed(update.version)}>
            <X size={16} />
          </button>
        )}
      </div>
      <InstallStatus u={updater} />
    </div>
  );
}

/** The Updates part of About: version, manual check, release notes, auto-check setting. */
export function UpdatesSection({ updater, auto, setAuto }: { updater: Updater; auto: boolean; setAuto(v: boolean): void }) {
  const s = updater.state;
  const update = foundUpdate(s);

  return (
    <Section title="Updates" aside={updater.current && <span className="text-[12px] text-ash tnum">Version {updater.current}</span>}>
      {update ? (
        <div>
          <p className="text-[14px]">
            <span className="font-semibold">{update.version}</span>
            <span className="text-ash"> is available{update.date ? `, released ${formatDate(update.date)}` : ""}.</span>
          </p>
          {update.body?.trim() && (
            <div className="panel-scroll mt-2 max-h-56 overflow-y-auto whitespace-pre-wrap rounded-lg border border-stone bg-void px-3 py-2 text-[13px] text-ash">
              {update.body.trim()}
            </div>
          )}
          <InstallStatus u={updater} />
        </div>
      ) : (
        <>
          <p className="text-[13px] text-ash" aria-live="polite">
            {s.kind === "checking" && "Checking GitHub for a newer release…"}
            {s.kind === "current" && "You have the latest version."}
            {s.kind === "error" && <span className="text-redstone">{s.message}</span>}
            {s.kind === "idle" && "New releases are downloaded from GitHub, and only installed if they're signed by SeedMap."}
          </p>
          <button className="btn mt-2.5 w-full" onClick={() => updater.checkNow(true)} disabled={s.kind === "checking"}>
            <RefreshCw size={15} className={s.kind === "checking" ? "animate-spin" : ""} /> Check for updates
          </button>
        </>
      )}
      <div className="-mx-2 mt-2">
        <Toggle checked={auto} onChange={setAuto} label="Check when SeedMap opens" />
      </div>
    </Section>
  );
}

function formatDate(raw: string): string {
  // The updater reports dates like "2026-12-19 16:14:00.0 +00:00:00".
  const d = new Date(raw.replace(" ", "T").replace(/\.\d+/, "").replace(/ \+00:00:00$/, "Z"));
  return Number.isNaN(d.getTime()) ? raw.slice(0, 10) : d.toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
}
