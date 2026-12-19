import { useEffect, useState } from "react";
import { AlertTriangle, FolderOpen, RefreshCw, X } from "lucide-react";
import { api, fmt, playerName, type Dim, type LocalWorld, type OpenedWorld, type Place } from "../lib/api";
import { MarkerSwatch } from "../lib/structures";
import { Section, Toggle } from "./controls";

interface Props {
  opened: OpenedWorld | null;
  opening: boolean;
  /** The map shows this world's seed, version and biome size. */
  matches: boolean;
  terrain: boolean;
  explored: boolean;
  players: boolean;
  setLayer(patch: { terrain?: boolean; explored?: boolean; players?: boolean }): void;
  pickFolder(): void;
  open(path: string): void;
  reload(): void;
  close(): void;
  useWorldSettings(): void;
  goTo(place: Place): void;
}

const DIM_NAME: Record<Dim, string> = { overworld: "Overworld", nether: "Nether", end: "End" };
const SHOWN = 5;

export function SavedWorld(p: Props) {
  return (
    <Section title="Saved world">
      {p.opened ? <Opened {...p} opened={p.opened} /> : <Picker {...p} />}
    </Section>
  );
}

function Picker(p: Props) {
  const [local, setLocal] = useState<LocalWorld[] | null>(null);
  const [all, setAll] = useState(false);
  useEffect(() => {
    api.findLocalWorlds().then(setLocal).catch(() => setLocal([]));
  }, []);
  const list = local ?? [];
  const shown = all ? list : list.slice(0, SHOWN);
  return (
    <div className="flex flex-col gap-3">
      <p className="text-[13px] text-ash">
        Open a world from your saves, or a server's world folder, to load its seed, players and the parts that have been explored.
      </p>
      <button className="btn w-full" onClick={p.pickFolder} disabled={p.opening}>
        <FolderOpen size={15} /> {p.opening ? "Opening…" : "Open world folder…"}
      </button>
      {local === null && <p className="text-[12px] text-ash">Looking for saves on this computer…</p>}
      {list.length > 0 && (
        <div>
          <h3 className="mb-1 text-[12px] text-ash">On this computer</h3>
          <ul className="-mx-2 flex flex-col">
            {shown.map((w) => (
              <li key={w.path}>
                <button
                  className="w-full rounded-lg px-2 py-1.5 text-left hover:bg-slab disabled:opacity-60"
                  title={w.path}
                  disabled={p.opening}
                  onClick={() => p.open(w.path)}
                >
                  <span className="block truncate text-[14px]">{w.name}</span>
                  <span className="block truncate text-[12px] text-ash">
                    {w.versionName ? `${w.versionName}, ` : ""}{w.source}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {list.length > SHOWN && (
            <button className="mt-1 text-[12px] text-ash hover:text-bone" onClick={() => setAll(!all)}>
              {all ? "Show fewer" : `Show all ${list.length}`}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function Opened(p: Props & { opened: OpenedWorld }) {
  const { info } = p.opened;
  const [allPlayers, setAllPlayers] = useState(false);
  const players = info.players.filter((pl) => pl.pos);
  const shownPlayers = allPlayers ? players : players.slice(0, SHOWN);
  const made = info.versionName ? `Made in ${info.versionName}` : "Version unknown";
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <div className="truncate text-[15px] font-semibold" title={info.path}>{info.name}</div>
          <div className="text-[12px] text-ash">{info.isServer ? `Server world. ${made}` : made}</div>
        </div>
        <button className="btn px-2 py-1" aria-label="Reload world" title="Reload from disk" onClick={p.reload} disabled={p.opening}>
          <RefreshCw size={14} />
        </button>
        <button className="btn px-2 py-1" aria-label="Close world" title="Close world" onClick={p.close}>
          <X size={14} />
        </button>
      </div>

      {!p.matches && info.seed && (
        <div className="rounded-lg border border-stone bg-void/60 p-2.5 text-[13px]">
          <p className="text-ash">The map is showing a different seed or version from this world.</p>
          <button className="btn btn-primary mt-2 w-full py-1 text-[13px]" onClick={p.useWorldSettings}>Show this world's seed</button>
        </div>
      )}

      {info.warnings.length > 0 && (
        <ul className="flex flex-col gap-1.5">
          {info.warnings.map((w) => (
            <li key={w} className="flex gap-2 text-[12px] leading-snug text-ash">
              <AlertTriangle size={14} className="mt-px flex-none text-glow" aria-hidden />
              <span>{w}</span>
            </li>
          ))}
        </ul>
      )}

      <div className="-mx-2 flex flex-col">
        <Toggle
          leading={<span className="h-[18px] w-[18px] flex-none rounded-[4px] bg-[linear-gradient(135deg,#79c05a_0_50%,#3f76e4_50%)]" />}
          checked={p.terrain && info.terrainSupported}
          onChange={(terrain) => info.terrainSupported && p.setLayer({ terrain })}
          label="Real terrain"
          hint={info.terrainSupported ? "Blocks saved in the world, drawn from above" : "Needs a world saved in 1.13 or later"}
        />
        <Toggle
          leading={<span className="h-[18px] w-[18px] flex-none rounded-[4px] border-2 border-cobble bg-void" />}
          checked={p.explored}
          onChange={(explored) => p.setLayer({ explored })}
          label="Explored area"
          hint="Darkens chunks no one has visited"
        />
        <Toggle
          leading={<MarkerSwatch kind="player" />}
          checked={p.players}
          onChange={(players) => p.setLayer({ players })}
          label="Players"
          hint={info.players.length === 0 ? "No player data saved" : "Positions, respawn points and last deaths"}
        />
      </div>

      {p.players && players.length > 0 && (
        <div>
          <h3 className="mb-1 text-[12px] text-ash">{players.length === 1 ? "1 player" : `${players.length} players`}</h3>
          <ul className="-mx-2 flex flex-col">
            {shownPlayers.map((pl) => (
              <li key={pl.uuid}>
                <button className="flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left hover:bg-slab" onClick={() => pl.pos && p.goTo(pl.pos)}>
                  <MarkerSwatch kind="player" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[14px]">{playerName(pl)}</span>
                    {pl.pos && (
                      <span className="block truncate text-[12px] text-ash tnum">
                        {DIM_NAME[pl.pos.dim]} {fmt.format(pl.pos.x)}, {fmt.format(pl.pos.y)}, {fmt.format(pl.pos.z)}
                      </span>
                    )}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {players.length > SHOWN && (
            <button className="mt-1 text-[12px] text-ash hover:text-bone" onClick={() => setAllPlayers(!allPlayers)}>
              {allPlayers ? "Show fewer" : `Show all ${players.length}`}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
