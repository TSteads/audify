/** Importing what another player on this PC keeps as files. */
import { open as openPicker } from "@tauri-apps/plugin-dialog";
import { FolderOpen, ScanSearch } from "lucide-react";
import { useEffect, useState } from "react";

import { Loading } from "../../components/controls";
import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { MusicPlayer, PlayerList } from "../../lib/types";
import { getSettings, useSetting } from "../../state/settings";
import { errorText, toastError } from "../../state/ui";
import { Picker, Progress } from "./Picker";

const PLAYLIST_FILES = ["m3u", "m3u8", "pls", "wpl", "zpl", "xspf", "asx"];

const PLAYERS: Record<MusicPlayer, { name: string; about: string; file?: { label: string; extensions: string[] } }> = {
  mediaPlayer: {
    name: "Media Player",
    about: "Audify looks through your Music folder, where Media Player and Windows Media Player keep songs and playlists.",
  },
  itunes: {
    name: "iTunes",
    about: "Audify reads the library file that iTunes shares with other programs. If it is not found, choose File > Library > Export Library in iTunes, then pick the exported file here.",
    file: { label: "Choose library file", extensions: ["xml"] },
  },
  other: {
    name: "Another app",
    about: "Choose the folder where the app keeps its music, or a playlist file it exported (M3U, PLS, WPL, ZPL or XSPF).",
    file: { label: "Choose playlist file", extensions: PLAYLIST_FILES },
  },
};

export function PlayerPage({ player }: { player: MusicPlayer }) {
  const { name, about, file } = PLAYERS[player];
  const [place, setPlace] = useState<string | null>(null);
  const [scanning, setScanning] = useState(false);
  const [lists, setLists] = useState<PlayerList[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copy, setCopy] = useState(() => getSettings().importMode !== "reference");
  const [started, setStarted] = useState<number[] | null>(null);
  const libraryPath = useSetting("libraryPath");

  useEffect(() => {
    if (player === "other") return;
    void api.playerPlaces().then(
      ([music, itunes]) => setPlace((now) => now ?? (player === "itunes" ? itunes : music)),
      () => {},
    );
  }, [player]);

  const scan = (where: string | null) => {
    setScanning(true);
    setError(null);
    setLists(null);
    setStarted(null);
    api
      .playerLists(player, where)
      .then(setLists, (problem) => setError(errorText(problem)))
      .finally(() => setScanning(false));
  };
  const choose = async (directory: boolean) => {
    try {
      const path = await openPicker({
        directory,
        title: directory ? "Choose a folder" : file!.label,
        filters: directory ? undefined : [{ name, extensions: file!.extensions }],
      });
      if (!path) return;
      setPlace(path);
      scan(path);
    } catch (problem) {
      toastError(problem);
    }
  };

  return (
    <>
      <header className="page-head">
        <h1>{name}</h1>
        <p>{about}</p>
      </header>
      {started ? (
        <Progress ids={started} onMore={() => setStarted(null)} />
      ) : (
        <>
          <div className="player-place">
            {place && (
              <button
                type="button"
                className="button primary"
                disabled={scanning}
                onClick={() => scan(place)}
              >
                <ScanSearch size={16} aria-hidden /> {lists ? "Scan again" : "Scan"}
              </button>
            )}
            {place && <code title={place}>{place}</code>}
            {player !== "itunes" && (
              <button
                type="button"
                className={place ? "button" : "button primary"}
                disabled={scanning}
                onClick={() => void choose(true)}
              >
                <FolderOpen size={16} aria-hidden /> {place ? "Another folder" : "Choose folder"}
              </button>
            )}
            {file && (
              <button
                type="button"
                className={place || player === "other" ? "button" : "button primary"}
                disabled={scanning}
                onClick={() => void choose(false)}
              >
                {file.label}
              </button>
            )}
          </div>
          {error && (
            <p className="dialog-error" role="alert">
              {error}
            </p>
          )}
          {scanning && <Loading />}
          {lists && (
            <Picker
              choices={lists.map((list) => ({
                key: list.id,
                kind: list.kind,
                name: list.name,
                detail: [
                  count(list.count, "song"),
                  list.missing > 0 && `${list.missing.toLocaleString()} not available`,
                ]
                  .filter(Boolean)
                  .join(" · "),
                blocked: list.count === 0 ? "None of its songs are on this PC" : undefined,
              }))}
              options={
                <select
                  className="select"
                  aria-label="What happens with the files"
                  title={copy ? `Copies go to ${libraryPath}` : undefined}
                  value={copy ? "copy" : "keep"}
                  onChange={(event) => setCopy(event.target.value === "copy")}
                >
                  <option value="copy">Copy into my library</option>
                  <option value="keep">Leave files where they are</option>
                </select>
              }
              onImport={async (keys) => {
                try {
                  setStarted(await api.importPlayerLists(player, place, keys, copy));
                } catch (problem) {
                  toastError(problem);
                }
              }}
            />
          )}
        </>
      )}
    </>
  );
}
