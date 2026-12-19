import { useCallback, useEffect, useRef, useState } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { getVersion } from "@tauri-apps/api/app";

/**
 * Updates come from the GitHub releases of the public repo: the app fetches
 * `latest.json` from the newest release, and only installs a download whose
 * signature matches the public key in tauri.conf.json.
 */
export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  | { kind: "available"; update: Update }
  | { kind: "downloading"; update: Update; got: number; total?: number }
  | { kind: "restarting"; update: Update }
  | { kind: "error"; message: string; update?: Update };

export interface Updater {
  state: UpdateState;
  /** The running app's version, e.g. "0.1.0". */
  current: string;
  /** Check now. Automatic checks stay quiet when they fail; manual ones report it. */
  checkNow(manual?: boolean): Promise<void>;
  /** Download the found update, install it and restart SeedMap. */
  install(): Promise<void>;
}

const AUTO_DELAY_MS = 4000;

export function useUpdater(auto: boolean): Updater {
  const [state, setState] = useState<UpdateState>({ kind: "idle" });
  const [current, setCurrent] = useState("");
  const busy = useRef(false);
  const stateRef = useRef(state);
  stateRef.current = state;

  useEffect(() => {
    getVersion().then(setCurrent, () => {});
  }, []);

  const checkNow = useCallback(async (manual = false) => {
    if (busy.current) return;
    busy.current = true;
    if (manual) setState({ kind: "checking" });
    try {
      const update = await check({ timeout: 20000 });
      setState(update ? { kind: "available", update } : { kind: "current" });
    } catch (e) {
      if (manual) setState({ kind: "error", message: describe(e, "check") });
    } finally {
      busy.current = false;
    }
  }, []);

  const install = useCallback(async () => {
    const s = stateRef.current;
    const update = s.kind === "available" || s.kind === "error" ? s.update : undefined;
    if (!update || busy.current) return;
    busy.current = true;
    let got = 0;
    let total: number | undefined;
    setState({ kind: "downloading", update, got });
    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") total = event.data.contentLength;
        else if (event.event === "Progress") got += event.data.chunkLength;
        else return setState({ kind: "restarting", update });
        setState({ kind: "downloading", update, got, total });
      });
      // On Windows the installer closes SeedMap itself; elsewhere restart into the new version.
      setState({ kind: "restarting", update });
      await relaunch();
    } catch (e) {
      setState({ kind: "error", message: describe(e, "install"), update });
    } finally {
      busy.current = false;
    }
  }, []);

  useEffect(() => {
    if (!auto) return;
    const t = window.setTimeout(() => checkNow(false), AUTO_DELAY_MS);
    return () => window.clearTimeout(t);
  }, [auto, checkNow]);

  return { state, current, checkNow, install };
}

function describe(e: unknown, step: "check" | "install"): string {
  const raw = String((e as { message?: string })?.message ?? e);
  if (/signature/i.test(raw)) {
    return "The download's signature didn't match, so it wasn't installed. Try again later.";
  }
  if (/valid release JSON|404|not found/i.test(raw)) {
    return "No release is published yet.";
  }
  if (/timed? ?out|dns|connect|network|offline|error sending request/i.test(raw)) {
    return step === "check"
      ? "Couldn't reach GitHub. Check your internet connection and try again."
      : "The download stopped. Check your internet connection and try again.";
  }
  return step === "check" ? `Couldn't check for updates: ${raw}` : `The update didn't install: ${raw}`;
}

export function formatBytes(n: number): string {
  return n >= 1 << 20 ? `${(n / (1 << 20)).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`;
}
