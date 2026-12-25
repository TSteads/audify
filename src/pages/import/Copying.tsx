/** Bringing over playlists without an account key: copied from the website or
 *  app, or taken from the copy of their data that Spotify sends its users. */
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openPicker } from "@tauri-apps/plugin-dialog";
import { AppWindow, ClipboardPaste, ExternalLink, FolderOpen, Trash2 } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";

import { IconButton } from "../../components/controls";
import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { Service, SongList } from "../../lib/types";
import { type CopiedList, keepCopied, useImports } from "../../state/imports";
import { attempt, errorText, toast, toastError } from "../../state/ui";
import { Cover, open } from "./parts";

interface Way {
  title: string;
  sites: { label: string; url: string; app?: boolean }[];
  steps: ReactNode[];
  note?: string;
}

const keys = (
  <>
    <kbd>Ctrl</kbd> + <kbd>A</kbd>, then <kbd>Ctrl</kbd> + <kbd>C</kbd>
  </>
);

const COPYING: Record<Service, Way> = {
  spotify: {
    title: "Copy from the Spotify app",
    sites: [{ label: "Open Spotify", url: "spotify:", app: true }],
    steps: [
      <>Open Liked Songs or a playlist in the Spotify app.</>,
      <>Click one of the songs, then press {keys}.</>,
      <>Come back here. The songs appear on this page, and you give the playlist its name.</>,
    ],
    note: "Spotify only copies links, so Audify looks up each title. Artists are not included, so please check the matches.",
  },
  soundcloud: {
    title: "Copy from the SoundCloud website",
    sites: [
      { label: "Open my likes", url: "https://soundcloud.com/you/likes" },
      { label: "Open my playlists", url: "https://soundcloud.com/you/sets" },
    ],
    steps: [
      <>Sign in if you are asked to, and open your likes or a playlist.</>,
      <>Scroll to the end, so that every track has loaded.</>,
      <>Press {keys}, and come back here. The tracks appear on this page.</>,
    ],
  },
  youtube: {
    title: "Copy from the YouTube website",
    sites: [
      { label: "Open my liked videos", url: "https://www.youtube.com/playlist?list=LL" },
      { label: "Open my playlists", url: "https://www.youtube.com/feed/playlists" },
      { label: "Open YouTube Music", url: "https://music.youtube.com/library/playlists" },
    ],
    steps: [
      <>Sign in if you are asked to, and open a playlist’s own page or your liked videos.</>,
      <>Scroll to the end, so that every video has loaded.</>,
      <>Press {keys}, and come back here. The songs appear on this page.</>,
    ],
  },
};

export function CopySongs({ service, onStarted }: { service: Service; onStarted: (ids: number[]) => void }) {
  const way = COPYING[service];
  const copied = useImports((s) => s.copied).filter((c) => c.list.service === service);
  const [apps, setApps] = useState<string[]>([]);
  const [hint, setHint] = useState<string | null>(null);

  const read = async (asked: boolean) => {
    try {
      const { list, hint } = await api.copiedList(service);
      setHint(hint);
      if (list && keepCopied(list)) toast(`${count(list.songs.length, "song")} copied`);
      else if (asked && !hint) {
        toast(list ? "These songs are in the list already" : "No songs were copied yet");
      }
    } catch (error) {
      if (asked) toastError(error);
    }
  };

  useEffect(() => {
    void api.mediaApps().then(setApps, () => {});
    const stop = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) void read(false);
    });
    const onPaste = (event: ClipboardEvent) => {
      if ((event.target as Element).closest?.("input, textarea")) return;
      event.preventDefault();
      void read(true);
    };
    document.addEventListener("paste", onPaste);
    return () => {
      void stop.then((unlisten) => unlisten());
      document.removeEventListener("paste", onPaste);
    };
  }, [service]);

  return (
    <>
      {copied.length > 0 && <CopiedLists copied={copied} onStarted={onStarted} />}
      <section className="setup" aria-labelledby="copy-title">
        <h2 id="copy-title">{way.title}</h2>
        <div className="page-actions">
          {way.sites
            .filter((site) => !site.app || apps.includes(service))
            .map(({ label, url, app }) => (
              <button key={url} type="button" className="button" onClick={() => open(url)}>
                {app ? <AppWindow size={16} aria-hidden /> : <ExternalLink size={16} aria-hidden />}
                {label}
              </button>
            ))}
        </div>
        <ol>
          {way.steps.map((step, i) => (
            <li key={i}>
              <span>{step}</span>
            </li>
          ))}
        </ol>
        <button type="button" className="button" onClick={() => void read(true)}>
          <ClipboardPaste size={16} aria-hidden /> Read what I copied
        </button>
        {hint && (
          <p className="dialog-error" role="alert">
            {hint}
          </p>
        )}
        <small>
          {way.note ?? "Repeat this for each playlist."} Audify only reads songs from what you copy,
          and only while this page is open.
        </small>
      </section>
      {service === "spotify" && <SpotifyData />}
    </>
  );
}

/** Spotify gives everyone a copy of their data, with playlists and likes. */
function SpotifyData() {
  const [error, setError] = useState<string | null>(null);
  const choose = async () => {
    setError(null);
    try {
      const path = await openPicker({ directory: true, title: "Choose the folder from Spotify" });
      if (!path) return;
      const lists = await api.spotifyExport([path]);
      const songs = lists.filter((list) => list.songs.length > 0);
      const kept = songs.filter(keepCopied).length;
      toast(kept > 0 ? `${count(kept, "list")} found` : "These lists are here already");
    } catch (problem) {
      setError(errorText(problem));
    }
  };
  return (
    <section className="setup" aria-labelledby="data-title">
      <h2 id="data-title">Use Spotify’s copy of your data</h2>
      <p>
        Brings over all playlists and Liked Songs at once, with titles and artists. Spotify prepares
        the copy when you ask for it, and emails you when it is ready. This can take a few days.
      </p>
      <ol>
        <li>
          <span>On Spotify’s privacy page, sign in and request your “Account data”.</span>
        </li>
        <li>
          <span>Download the ZIP file from Spotify’s email, and unpack it.</span>
        </li>
        <li>
          <span>Choose the unpacked folder here.</span>
        </li>
      </ol>
      <div className="page-actions">
        <button
          type="button"
          className="button"
          onClick={() => open("https://www.spotify.com/account/privacy/")}
        >
          <ExternalLink size={16} aria-hidden /> Open privacy page
        </button>
        <button type="button" className="button" onClick={() => void choose()}>
          <FolderOpen size={16} aria-hidden /> Choose folder
        </button>
      </div>
      {error && (
        <p className="dialog-error" role="alert">
          {error}
        </p>
      )}
      <small>Only the playlist and library files are read. Nothing else in the folder is opened.</small>
    </section>
  );
}

function CopiedLists({
  copied,
  onStarted,
}: {
  copied: CopiedList[];
  onStarted: (ids: number[]) => void;
}) {
  const [busy, setBusy] = useState(false);
  const picked = copied.filter((c) => c.picked);
  const nameless = picked.some((c) => c.list.kind !== "liked" && !c.list.name.trim());
  const patch = (key: number, change: { picked?: boolean; list?: Partial<SongList> }) =>
    useImports.setState((s) => ({
      copied: s.copied.map((c) =>
        c.key === key ? { ...c, ...change, list: { ...c.list, ...change.list } } : c,
      ),
    }));
  const pickAll = (on: boolean) => copied.forEach((c) => patch(c.key, { picked: on }));
  const remove = (keys: number[]) =>
    useImports.setState((s) => ({ copied: s.copied.filter((c) => !keys.includes(c.key)) }));

  const run = async () => {
    setBusy(true);
    const started: number[] = [];
    const done: number[] = [];
    for (const { key, list } of picked) {
      const ok = await attempt(api.importSongs(list).then((id) => void started.push(id)));
      if (!ok) break;
      done.push(key);
    }
    remove(done);
    setBusy(false);
    if (started.length > 0) onStarted(started);
  };

  return (
    <section className="copied">
      <h2 className="section-title">Ready to import</h2>
      <div className="toolbar">
        <button
          type="button"
          className="button primary"
          disabled={busy || picked.length === 0 || nameless}
          onClick={() => void run()}
        >
          {picked.length === copied.length ? "Import all" : `Import ${picked.length} selected`}
        </button>
        <label className="check">
          <input
            type="checkbox"
            checked={picked.length === copied.length}
            onChange={() => pickAll(picked.length !== copied.length)}
          />
          Select all
        </label>
        {nameless && <span className="toolbar-note">Please name every playlist</span>}
      </div>
      <ul>
        {copied.map(({ key, picked, list }) => {
          const liked = list.kind === "liked";
          const label = liked ? "Liked Songs" : list.name || "this playlist";
          return (
            <li key={key}>
              <input
                type="checkbox"
                aria-label={`Import ${label}`}
                checked={picked}
                onChange={() => patch(key, { picked: !picked })}
              />
              <Cover name={label} kind={liked ? "liked" : "playlist"} />
              {liked ? (
                <strong>Liked Songs</strong>
              ) : (
                <input
                  className="input"
                  aria-label="Playlist name"
                  placeholder="Name of the playlist"
                  value={list.name}
                  maxLength={200}
                  onChange={(event) => patch(key, { list: { name: event.target.value } })}
                />
              )}
              <span className="toolbar-note">{count(list.songs.length, "song")}</span>
              <label className="check">
                <input
                  type="checkbox"
                  checked={liked}
                  onChange={() => patch(key, { list: { kind: liked ? "playlist" : "liked" } })}
                />
                My likes
              </label>
              <IconButton
                icon={Trash2}
                size={16}
                label={`Remove ${label} from this list`}
                onClick={() => remove([key])}
              />
            </li>
          );
        })}
      </ul>
      <small>Fewer songs than expected? Scroll to the end of the page there, and copy it again.</small>
    </section>
  );
}
