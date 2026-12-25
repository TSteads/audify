import { convertFileSrc } from "@tauri-apps/api/core";
import { Copy, ImageIcon, Link2, X } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";

import { api } from "../lib/api";
import { count, fileName, time } from "../lib/format";
import type { Track, TrackEdit } from "../lib/types";
import { pickImage } from "../state/importing";
import { trackCache, useLibrary, useTrack } from "../state/library";
import { useSetting, updateSettings } from "../state/settings";
import { closeDialog, type Dialog, errorText, toast, toastError, useUi } from "../state/ui";
import { Artwork, PlaylistArtwork } from "./Artwork";
import { IconButton, Loading, Switch } from "./controls";

export function Dialogs() {
  const dialog = useUi((s) => s.dialog);
  if (!dialog) return null;
  switch (dialog.type) {
    case "prompt":
      return <PromptDialog key={dialog.title} dialog={dialog} />;
    case "confirm":
      return <ConfirmDialog dialog={dialog} />;
    case "import":
      return <ImportDialog dialog={dialog} />;
    case "findSong":
      return <FindSong dialog={dialog} />;
    case "editTracks":
      return <EditTracks ids={dialog.ids} />;
    case "editPlaylist":
      return <EditPlaylist dialog={dialog} />;
  }
}

type Of<T extends Dialog["type"]> = Extract<Dialog, { type: T }>;

function Frame({
  title,
  children,
  onSubmit,
  submit,
  danger,
  busy,
  error,
  wide,
  footer,
}: {
  title: string;
  children: ReactNode;
  onSubmit?: () => void;
  submit?: string;
  danger?: boolean;
  busy?: boolean;
  error?: string | null;
  wide?: boolean;
  footer?: ReactNode;
}) {
  const element = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    // The native dialog traps the focus and closes on Escape.
    const dialog = element.current!;
    dialog.showModal();
    // Start in the first text field, or on the main button when there is none.
    dialog
      .querySelector<HTMLElement>(".dialog-body input:not([type]), .dialog-body textarea, [type=submit]")
      ?.focus();
    return () => dialog.close();
  }, []);
  return (
    <dialog
      ref={element}
      className="dialog"
      data-wide={wide || undefined}
      aria-label={title}
      onCancel={(event) => {
        event.preventDefault();
        closeDialog();
      }}
      onPointerDown={(event) => event.target === element.current && closeDialog()}
    >
      <form
        onSubmit={(event: FormEvent) => {
          event.preventDefault();
          if (!busy) (onSubmit ?? closeDialog)();
        }}
      >
        <header>
          <h2>{title}</h2>
          <IconButton icon={X} label="Close" onClick={closeDialog} />
        </header>
        <div className="dialog-body">{children}</div>
        {error && (
          <p className="dialog-error" role="alert">
            {error}
          </p>
        )}
        <footer>
          {footer}
          {onSubmit && (
            <button type="button" className="button" onClick={closeDialog}>
              Cancel
            </button>
          )}
          <button
            type="submit"
            className={`button ${danger ? "danger" : "primary"}`}
            disabled={busy}
          >
            {submit ?? "Done"}
          </button>
        </footer>
      </form>
    </dialog>
  );
}

/** Runs a dialog's action; the dialog closes only if it worked. */
function useSubmit(action: () => Promise<unknown>) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const submit = () => {
    const { dialog } = useUi.getState();
    setBusy(true);
    setError(null);
    action().then(
      () => {
        // The action may have opened a follow-up dialog; leave that one open.
        if (useUi.getState().dialog === dialog) closeDialog();
      },
      (problem) => {
        setBusy(false);
        setError(errorText(problem));
      },
    );
  };
  return { busy, error, onSubmit: submit };
}

function PromptDialog({ dialog }: { dialog: Of<"prompt"> }) {
  const [value, setValue] = useState(dialog.value);
  const form = useSubmit(() => dialog.run(value));
  return (
    <Frame title={dialog.title} submit={dialog.confirm} {...form} busy={form.busy || !value.trim()}>
      <label className="field">
        <span>{dialog.label}</span>
        <input
          value={value}
          maxLength={200}
          onFocus={(event) => event.target.select()}
          onChange={(event) => setValue(event.target.value)}
        />
      </label>
    </Frame>
  );
}

function ConfirmDialog({ dialog }: { dialog: Of<"confirm"> }) {
  const [option, setOption] = useState(false);
  const form = useSubmit(() => dialog.run(option));
  return (
    <Frame title={dialog.title} submit={dialog.confirm} danger={dialog.danger} {...form}>
      <p>{dialog.text}</p>
      {dialog.option && (
        <label className="check">
          <input
            type="checkbox"
            checked={option}
            onChange={(event) => setOption(event.target.checked)}
          />
          {dialog.option}
        </label>
      )}
    </Frame>
  );
}

function ImportDialog({ dialog }: { dialog: Of<"import"> }) {
  const { paths, hasFolder } = dialog;
  const playlists = useLibrary((s) => s.playlists);
  const libraryPath = useSetting("libraryPath");
  const [copy, setCopy] = useState(true);
  const [watch, setWatch] = useState(true);
  const [playlist, setPlaylist] = useState(dialog.playlist?.toString() ?? "");
  const [remember, setRemember] = useState(false);
  const form = useSubmit(async () => {
    if (remember) updateSettings({ importMode: copy ? "copy" : "reference" });
    await api.importPaths(paths, copy, playlist ? Number(playlist) : null, hasFolder && !copy && watch);
  });
  const what = paths.length === 1 ? `“${fileName(paths[0])}”` : count(paths.length, "item");

  return (
    <Frame title={`Import ${what}`} submit="Import" {...form}>
      <div className="choices" role="radiogroup" aria-label="How to import">
        <label className="choice">
          <input type="radio" name="mode" checked={copy} onChange={() => setCopy(true)} />
          <Copy size={20} />
          <span>
            <strong>Copy into my library</strong>
            <small>
              Audify keeps its own organised copy in {libraryPath}. You can move or delete the
              originals later.
            </small>
          </span>
        </label>
        <label className="choice">
          <input type="radio" name="mode" checked={!copy} onChange={() => setCopy(false)} />
          <Link2 size={20} />
          <span>
            <strong>Leave files where they are</strong>
            <small>Uses no extra space. Songs stop playing if the files are moved or deleted.</small>
          </span>
        </label>
      </div>
      {hasFolder && !copy && (
        <div className="row-setting">
          <span>Keep checking this folder for new songs</span>
          <Switch checked={watch} onChange={setWatch} label="Keep checking this folder" />
        </div>
      )}
      {playlists.length > 0 && (
        <label className="field">
          <span>Add to playlist</span>
          <select value={playlist} onChange={(event) => setPlaylist(event.target.value)}>
            <option value="">None</option>
            {playlists.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
      )}
      <label className="check">
        <input
          type="checkbox"
          checked={remember}
          onChange={(event) => setRemember(event.target.checked)}
        />
        Always import this way. You can change it in Settings.
      </label>
    </Frame>
  );
}

function FindSong({ dialog }: { dialog: Of<"findSong"> }) {
  const [query, setQuery] = useState(dialog.query);
  const [ids, setIds] = useState<number[] | null>(null);
  const [chosen, setChosen] = useState<number | null>(null);
  const form = useSubmit(() => dialog.run(chosen!));
  useEffect(() => {
    let active = true;
    const timer = setTimeout(() => {
      const found = query.trim() ? api.search(query) : api.trackIds({ type: "all" });
      found.then((result) => {
        const { ids } = "songs" in result ? result.songs : result;
        if (active) setIds(ids.slice(0, 50));
      }, toastError);
    }, 120);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [query]);
  return (
    <Frame title={dialog.title} submit="Use this song" wide {...form} busy={form.busy || !chosen}>
      <input
        value={query}
        placeholder="Search your library"
        aria-label="Search your library"
        spellCheck={false}
        onFocus={(event) => event.target.select()}
        onChange={(event) => {
          setQuery(event.target.value);
          setChosen(null);
        }}
      />
      <div className="find-list" role="radiogroup" aria-label="Songs" data-scroller>
        {ids?.map((id) => (
          <FindRow key={id} id={id} chosen={chosen === id} onChoose={() => setChosen(id)} />
        ))}
        {ids?.length === 0 && <p>Nothing in your library matches. Try only a part of the title.</p>}
      </div>
    </Frame>
  );
}

function FindRow({ id, chosen, onChoose }: { id: number; chosen: boolean; onChoose: () => void }) {
  const track = useTrack(id);
  return (
    <button type="button" role="radio" aria-checked={chosen} onClick={onChoose}>
      <Artwork id={track?.artwork} name={track?.title ?? ""} kind="song" />
      <span>
        <strong>{track?.title}</strong>
        <small>{track && [track.artist, track.album].filter(Boolean).join(" · ")}</small>
      </span>
      <time>{track && time(track.duration)}</time>
    </button>
  );
}

const TEXT_FIELDS = ["artist", "album", "albumArtist", "genre"] as const;
const NUMBER_FIELDS = ["year", "trackNo", "discNo"] as const;
type FieldName = "title" | (typeof TEXT_FIELDS)[number] | (typeof NUMBER_FIELDS)[number];

const LABELS: Record<FieldName, string> = {
  title: "Title",
  artist: "Artist",
  album: "Album",
  albumArtist: "Album artist",
  genre: "Genre",
  year: "Year",
  trackNo: "Track",
  discNo: "Disc",
};

/** The value all songs share, or null when they differ. */
function shared(tracks: Track[], field: FieldName): string | null {
  const values = new Set(tracks.map((t) => String(t[field] ?? "")));
  return values.size === 1 ? [...values][0] : null;
}

function EditTracks({ ids }: { ids: number[] }) {
  const [tracks, setTracks] = useState<Track[] | null>(null);
  useEffect(() => {
    trackCache.fetch(ids).then(setTracks, (error) => {
      toastError(error);
      closeDialog();
    });
  }, [ids]);
  if (!tracks) {
    return (
      <Frame title="Edit details" busy>
        <Loading />
      </Frame>
    );
  }
  return <EditTracksForm tracks={tracks} />;
}

function EditTracksForm({ tracks }: { tracks: Track[] }) {
  const single = tracks.length === 1;
  const writeTags = useSetting("writeTags");
  const [values, setValues] = useState<Partial<Record<FieldName, string>>>({});
  const [artwork, setArtwork] = useState<string | null | undefined>(undefined);

  const form = useSubmit(async () => {
    const edit: TrackEdit = {};
    if (values.title !== undefined) {
      if (!values.title.trim()) throw new Error("Please enter a title");
      edit.title = values.title;
    }
    for (const field of TEXT_FIELDS) {
      const value = values[field];
      if (value !== undefined) edit[field] = value.trim() || null;
    }
    for (const field of NUMBER_FIELDS) {
      const value = values[field]?.trim();
      if (value === undefined) continue;
      if (value && !/^[1-9]\d{0,3}$/.test(value)) {
        throw new Error(`${LABELS[field]} must be a number from 1 to 9999`);
      }
      edit[field] = value ? Number(value) : null;
    }
    if (artwork !== undefined) edit.artwork = artwork;
    if (Object.keys(edit).length === 0) return;
    const problems = await api.editTracks(tracks.map((t) => t.id), edit);
    if (problems.length > 0) {
      const more = problems.length > 1 ? ` (and ${problems.length - 1} more)` : "";
      toast(`Saved in Audify, but not in the file. ${problems[0]}${more}`, { tone: "error" });
    } else {
      toast("Details saved");
    }
  });

  const input = (field: FieldName) => {
    const original = shared(tracks, field);
    return (
      <label key={field} className="field">
        <span>{LABELS[field]}</span>
        <input
          value={values[field] ?? original ?? ""}
          placeholder={original === null ? "Multiple values" : ""}
          inputMode={(NUMBER_FIELDS as readonly string[]).includes(field) ? "numeric" : undefined}
          onChange={(event) => setValues((v) => ({ ...v, [field]: event.target.value }))}
        />
      </label>
    );
  };

  const covers = new Set(tracks.map((t) => t.artwork));
  const cover = covers.size === 1 ? tracks[0].artwork : null;
  const writes =
    writeTags === "all" || (writeTags === "managed" && tracks.some((t) => t.managed));
  return (
    <Frame title={single ? "Edit details" : `Edit ${tracks.length} songs`} submit="Save" wide {...form}>
      <div className="edit-tracks">
        <div className="edit-art">
          {artwork ? (
            <div className="artwork">
              <img src={convertFileSrc(artwork)} alt="New artwork" />
            </div>
          ) : (
            <Artwork
              id={artwork === null ? null : cover}
              name={tracks[0].album ?? tracks[0].title}
              kind="album"
              size="large"
            />
          )}
          <button
            type="button"
            className="button small"
            onClick={() => void pickImage().then((path) => path && setArtwork(path))}
          >
            <ImageIcon size={15} /> Choose artwork
          </button>
          {(artwork || (artwork === undefined && [...covers].some(Boolean))) && (
            <button type="button" className="quiet-button" onClick={() => setArtwork(null)}>
              Remove artwork
            </button>
          )}
        </div>
        <div className="edit-fields">
          {single && input("title")}
          {TEXT_FIELDS.map(input)}
          <div className="field-row">{NUMBER_FIELDS.map(input)}</div>
        </div>
      </div>
      {single && tracks[0].service && (
        <dl className="file-facts">
          <dt>Plays from</dt>
          <dd title={tracks[0].url ?? undefined}>{tracks[0].url}</dd>
        </dl>
      )}
      {single && !tracks[0].service && (
        <dl className="file-facts">
          <dt>File</dt>
          <dd title={tracks[0].path}>{tracks[0].path}</dd>
          <dt>Format</dt>
          <dd>
            {[
              tracks[0].format,
              tracks[0].bitrate && `${tracks[0].bitrate} kbps`,
              tracks[0].sampleRate && `${tracks[0].sampleRate / 1000} kHz`,
            ]
              .filter(Boolean)
              .join(", ")}
          </dd>
        </dl>
      )}
      <p className="dialog-note">
        {writes
          ? writeTags === "all"
            ? "Changes are also written to the audio files."
            : "Changes are also written to files Audify copied. Your originals stay as they are."
          : "Changes are kept in Audify. The audio files stay as they are."}
      </p>
    </Frame>
  );
}

function EditPlaylist({ dialog }: { dialog: Of<"editPlaylist"> }) {
  const { playlist } = dialog;
  const [name, setName] = useState(playlist.name);
  const [description, setDescription] = useState(playlist.description);
  const [artwork, setArtwork] = useState<string | null | undefined>(undefined);
  const form = useSubmit(async () => {
    await api.updatePlaylist(playlist.id, { name, description });
    if (artwork !== undefined) await api.setPlaylistArtwork(playlist.id, artwork);
  });
  const automatic = { ...playlist, artwork: null };
  return (
    <Frame title="Edit playlist" submit="Save" wide {...form} busy={form.busy || !name.trim()}>
      <div className="edit-tracks">
        <div className="edit-art">
          {artwork ? (
            <div className="artwork">
              <img src={convertFileSrc(artwork)} alt="New artwork" />
            </div>
          ) : (
            <PlaylistArtwork playlist={artwork === null ? automatic : playlist} size="large" />
          )}
          <button
            type="button"
            className="button small"
            onClick={() => void pickImage().then((path) => path && setArtwork(path))}
          >
            <ImageIcon size={15} /> Choose artwork
          </button>
          {(artwork || (artwork === undefined && playlist.artwork)) && (
            <button type="button" className="quiet-button" onClick={() => setArtwork(null)}>
              Use album covers
            </button>
          )}
        </div>
        <div className="edit-fields">
          <label className="field">
            <span>Name</span>
            <input value={name} maxLength={200} onChange={(e) => setName(e.target.value)} />
          </label>
          <label className="field">
            <span>Description</span>
            <textarea
              rows={5}
              value={description}
              maxLength={1000}
              onChange={(e) => setDescription(e.target.value)}
            />
          </label>
        </div>
      </div>
    </Frame>
  );
}
