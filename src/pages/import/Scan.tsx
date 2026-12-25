import { open } from "@tauri-apps/plugin-dialog";
import { AppWindow, Folder, HardDrive, ScanSearch, Plus } from "lucide-react";
import { useEffect, useState } from "react";

import { Loading, Switch } from "../../components/controls";
import { api } from "../../lib/api";
import type { Place } from "../../lib/types";
import { review } from "../../state/imports";
import { toastError } from "../../state/ui";

const ICONS = { folder: Folder, app: AppWindow, drive: HardDrive };

export function ScanPage() {
  const [places, setPlaces] = useState<Place[] | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [skipShort, setSkipShort] = useState(true);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api.scanPlaces().then(setPlaces, toastError);
  }, []);

  const toggle = (path: string) => {
    const next = new Set(chosen);
    if (!next.delete(path)) next.add(path);
    setChosen(next);
  };
  const add = async () => {
    try {
      const paths = await open({ multiple: true, directory: true, title: "Choose folders to search" });
      if (!paths?.length) return;
      const known = new Set(places?.map((p) => p.path));
      const added = paths
        .filter((path) => !known.has(path))
        .map((path): Place => ({ path, name: path.split("\\").pop() || path, kind: "folder" }));
      setPlaces([...(places ?? []), ...added]);
      setChosen(new Set([...chosen, ...paths]));
    } catch (error) {
      toastError(error);
    }
  };

  return (
    <div className="settings">
      <header className="page-head with-icon">
        <span className="page-icon">
          <ScanSearch size={26} />
        </span>
        <div>
          <h1>Scan computer</h1>
          <p>
            Only the places you tick are searched. Windows, program files and the private data of
            other apps are always left out.
          </p>
        </div>
      </header>
      {!places ? (
        <Loading />
      ) : (
        <>
          <div className="places">
            {places.map(({ path, name, kind }) => {
              const Icon = ICONS[kind];
              return (
                <label key={path} className="place">
                  <input type="checkbox" checked={chosen.has(path)} onChange={() => toggle(path)} />
                  <Icon size={20} strokeWidth={1.7} />
                  <span>
                    <strong>{kind === "app" ? `${name} music folder` : name}</strong>
                    <small title={path}>{kind === "drive" ? "The whole drive. This can take a while." : path}</small>
                  </span>
                </label>
              );
            })}
            <button type="button" className="place" onClick={() => void add()}>
              <Plus size={20} />
              <span>
                <strong>Another folder…</strong>
              </span>
            </button>
          </div>
          <div className="row-setting scan-option">
            <span>Leave out sounds shorter than 30 seconds</span>
            <Switch checked={skipShort} onChange={setSkipShort} label="Leave out short sounds" />
          </div>
          <button
            type="button"
            className="button primary"
            disabled={busy || chosen.size === 0}
            onClick={() => {
              setBusy(true);
              const paths = places.map((p) => p.path).filter((path) => chosen.has(path));
              void review(
                api.importReadFiles("scan", paths, { shortest: skipShort ? 30 : 0 }),
              ).then(() => setBusy(false));
            }}
          >
            Search {chosen.size === 1 ? "this place" : chosen.size > 1 ? `these ${chosen.size} places` : ""}
          </button>
        </>
      )}
    </div>
  );
}
