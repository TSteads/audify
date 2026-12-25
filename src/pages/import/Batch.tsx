/** One import: what was found, what happens with it, and how it went. */
import { useVirtualizer } from "@tanstack/react-virtual";
import { Check, FileQuestion, SearchCheck, Trash2, X } from "lucide-react";
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { Scroller } from "../../App";
import { EmptyState, IconButton, Loading } from "../../components/controls";
import { api } from "../../lib/api";
import { count, fileName, time } from "../../lib/format";
import type { Destination, ImportBatch, ImportItem, ImportOptions } from "../../lib/types";
import {
  isBusy,
  loadItems,
  outcome,
  putItems,
  removeImport,
  SERVICES,
  shareOf,
  SOURCES,
  useImports,
} from "../../state/imports";
import { useLibrary, useTrack } from "../../state/library";
import { navigate } from "../../state/nav";
import { player } from "../../state/player";
import { useSetting } from "../../state/settings";
import { attempt, openDialog, toastError } from "../../state/ui";
import { NotFound } from "../Collections";
import { FilterField } from "../Library";
import { Cover, open, SourceLink } from "./parts";

type View = "all" | "owned" | "check" | "missing" | "new" | "existing" | "done" | "failed";

const VIEWS: { id: View; label: string }[] = [
  { id: "all", label: "All" },
  { id: "new", label: "New" },
  { id: "existing", label: "Already in library" },
  { id: "owned", label: "On this PC" },
  { id: "check", label: "Please check" },
  { id: "missing", label: "Plays online" },
  { id: "done", label: "Imported" },
  { id: "failed", label: "Failed" },
];

function viewOf(item: ImportItem): View {
  switch (item.status) {
    case "failed":
      return "failed";
    case "duplicate":
      return "existing";
    case "added":
      return "done";
    case "matched":
      return "owned";
    case "linked":
      if (item.kind === "artist") return "done";
      return item.matchLevel === "check" ? "check" : "missing";
  }
  if (item.kind === "file" || item.kind === "download") {
    return isKnown(item) ? "existing" : "new";
  }
  if (item.kind === "artist") return "new";
  if (item.matchId === null) return "missing";
  return item.matchLevel === "check" ? "check" : "owned";
}

/** The library already has this file, or the song it would be. */
const isKnown = (item: ImportItem) => item.matchLevel === "exists" || item.matchLevel === "good";

const canPick = (item: ImportItem) => item.status === "ready";

export function BatchPage({ id, scroller }: { id: number; scroller: Scroller }) {
  const batch = useImports((s) => s.batches.find((b) => b.id === id));
  const items = useImports((s) => s.items[id]);
  const exists = batch !== undefined;
  useEffect(() => {
    if (exists) loadItems(id).catch(toastError);
  }, [id, exists]);

  if (!batch) return <NotFound what="import" />;
  return (
    <div className="batch-page">
      <Head batch={batch} />
      {!items ? <Loading /> : <Review key={id} batch={batch} items={items} scroller={scroller} />}
    </div>
  );
}

function Head({ batch }: { batch: ImportBatch }) {
  const busy = isBusy(batch);
  const steps = useImports((s) => s.steps[batch.id]);
  const share = shareOf(steps);
  const failed = batch.counts.failed ?? 0;
  const playlists = useLibrary((s) => s.playlists);
  const playlist = playlists.find((p) => p.id === batch.playlistId);
  return (
    <header className="page-head batch-head">
      {(batch.artworkUrl || ["spotify", "soundcloud", "youtube"].includes(batch.source)) && (
        <Cover url={batch.artworkUrl} name={batch.name} kind="playlist" />
      )}
      <div>
        <h1 title={batch.name}>{batch.name}</h1>
        <p>
          {SOURCES[batch.source] ?? "Import"}
          {batch.total > 0 && ` · ${count(batch.total, "item")}`}
          {batch.state === "done" && outcome(batch) && ` · ${outcome(batch)}`}
          {batch.url && <SourceLink url={batch.url} service={batch.source === "url" ? "web" : batch.source} />}
        </p>
        {batch.error && (
          <p className="batch-error" role="alert">
            {batch.error}
          </p>
        )}
        {busy && (
          <div className="batch-progress" role="status">
            <div className="progress" data-indeterminate={share === null || undefined}>
              <div style={share === null ? undefined : { width: `${share * 100}%` }} />
            </div>
            <span>
              {batch.state === "reading" ? "Reading details" : "Importing"}
              {steps ? ` ${steps.done.toLocaleString()} of ${steps.total.toLocaleString()}` : "…"}
            </span>
          </div>
        )}
      </div>
      <div className="page-actions">
        {busy ? (
          <button
            type="button"
            className="button"
            onClick={() => void attempt(api.importCancel(batch.id))}
          >
            <X size={16} /> Cancel import
          </button>
        ) : (
          <>
            {playlist && (
              <button
                type="button"
                className="button"
                onClick={() => navigate({ page: "playlist", id: playlist.id })}
              >
                Open playlist
              </button>
            )}
            {failed > 0 && (
              <button
                type="button"
                className="button"
                onClick={() => void attempt(api.importRetry(batch.id))}
              >
                Retry {failed === 1 ? "1 failed" : `${failed.toLocaleString()} failed`}
              </button>
            )}
            <IconButton
              icon={Trash2}
              label="Remove from your imports"
              onClick={() => void removeImport(batch.id)}
            />
          </>
        )}
      </div>
    </header>
  );
}

function Review({
  batch,
  items,
  scroller,
}: {
  batch: ImportBatch;
  items: Map<number, ImportItem>;
  scroller: Scroller;
}) {
  const [view, setView] = useState<View>("all");
  const [filter, setFilter] = useState("");
  // Everything is picked at first, including items that are still being found.
  const [left, setLeft] = useState<ReadonlySet<number>>(new Set());
  const busy = isBusy(batch);

  const list = useMemo(() => [...items.values()].sort((a, b) => a.position - b.position), [items]);
  const counts = useMemo(() => {
    const counts: Partial<Record<View, number>> = { all: list.length };
    for (const item of list) counts[viewOf(item)] = (counts[viewOf(item)] ?? 0) + 1;
    return counts;
  }, [list]);
  const current = counts[view] ? view : "all";
  const wanted = filter.trim().toLowerCase();
  const shown = list.filter(
    (item) =>
      (current === "all" || viewOf(item) === current) &&
      (!wanted ||
        `${item.title} ${item.artist ?? ""} ${item.album ?? ""}`.toLowerCase().includes(wanted)),
  );

  const isPicked = (item: ImportItem) => canPick(item) && !left.has(item.id);
  const picked = list.filter(isPicked);
  const pickable = shown.filter(canPick);
  const allShown = pickable.length > 0 && pickable.every(isPicked);
  const pickAll = (on: boolean) => {
    const next = new Set(left);
    for (const item of pickable) {
      if (on) next.delete(item.id);
      else next.add(item.id);
    }
    setLeft(next);
  };
  const toggle = (item: ImportItem) => {
    const next = new Set(left);
    if (!next.delete(item.id)) next.add(item.id);
    setLeft(next);
  };

  if (list.length === 0) {
    return batch.state === "reading" ? null : (
      <EmptyState icon={FileQuestion} title="Nothing was found">
        {batch.source === "scan" || batch.source === "folder"
          ? "There are no music files Audify can play in these places."
          : "There is nothing to import here."}
      </EmptyState>
    );
  }
  const toCheck = list.filter((i) => viewOf(i) === "check").length;
  const views = VIEWS.filter(({ id }) => counts[id]);
  return (
    <>
      <div className="toolbar sticky">
        {pickable.length > 0 && !busy && (
          <label className="check">
            <input
              type="checkbox"
              aria-label="Select all shown"
              checked={allShown}
              ref={(box) => {
                if (box) box.indeterminate = !allShown && pickable.some(isPicked);
              }}
              onChange={() => pickAll(!allShown)}
            />
          </label>
        )}
        {views.length > 2 && (
          <div className="chips" role="group" aria-label="Show">
            {views.map(({ id, label }) => (
              <button
                key={id}
                type="button"
                aria-pressed={current === id}
                onClick={() => setView(id)}
              >
                {label} <span>{counts[id]!.toLocaleString()}</span>
              </button>
            ))}
          </div>
        )}
        <span className="spacer" />
        {toCheck > 0 && !busy && (
          <button
            type="button"
            className="quiet-button"
            onClick={() =>
              api.importAcceptMatches(batch.id).then((all) => putItems(batch.id, all), toastError)
            }
          >
            <SearchCheck size={15} /> Accept all matches
          </button>
        )}
        <FilterField value={filter} onChange={setFilter} />
      </div>
      <Rows
        items={shown}
        scroller={scroller}
        row={(item) => (
          <Row item={item} busy={busy} picked={isPicked(item)} onPick={() => toggle(item)} />
        )}
      />
      {!busy && list.some(canPick) && <Footer batch={batch} picked={picked} items={list} />}
    </>
  );
}

function Rows({
  items,
  row,
  scroller,
}: {
  items: ImportItem[];
  row: (item: ImportItem) => ReactNode;
  scroller: Scroller;
}) {
  const list = useRef<HTMLDivElement>(null);
  const [margin, setMargin] = useState(0);
  useLayoutEffect(() => {
    if (!list.current || !scroller.current) return;
    const top =
      list.current.getBoundingClientRect().top - scroller.current.getBoundingClientRect().top;
    setMargin(top + scroller.current.scrollTop);
  });
  const rows = useVirtualizer({
    count: items.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => 58,
    overscan: 8,
    scrollMargin: margin,
  });
  return (
    <div
      ref={list}
      className="online-list import-list"
      data-files={items.every((item) => item.kind === "file") || undefined}
      style={{ height: rows.getTotalSize() }}
    >
      {rows.getVirtualItems().map(({ index, start }) => (
        <div
          key={items[index].id}
          className="online-row import-row"
          data-status={items[index].status}
          style={{ position: "absolute", transform: `translateY(${start - margin}px)` }}
        >
          {row(items[index])}
        </div>
      ))}
    </div>
  );
}

function Row({
  item,
  busy,
  picked,
  onPick,
}: {
  item: ImportItem;
  busy: boolean;
  picked: boolean;
  onPick: () => void;
}) {
  const details = [item.artist, item.album].filter(Boolean).join(" · ");
  // Links can still be connected with a song after the import.
  const editable = !busy && (canPick(item) || item.status === "linked") && item.kind === "link";
  return (
    <>
      <span className="import-pick">
        {canPick(item) && !busy && (
          <input
            type="checkbox"
            aria-label={`Import ${item.title}`}
            checked={picked}
            onChange={onPick}
          />
        )}
        {(item.status === "added" || item.status === "matched") && <Check size={17} aria-hidden />}
      </span>
      <Cover
        id={item.artworkId}
        url={item.artworkUrl}
        name={item.title}
        kind={item.kind === "artist" ? "artist" : "song"}
      />
      <span className="online-title">
        <strong title={item.path ?? item.title}>{item.title}</strong>
        <small title={details || undefined}>{details || (item.path && fileName(item.path))}</small>
      </span>
      <Status item={item} />
      <time>{item.duration !== null && time(item.duration)}</time>
      <span className="import-actions">
        {item.url && <SourceLink url={item.url} service={item.service} />}
        {editable && <MatchButtons item={item} />}
        {item.trackId !== null && item.status !== "failed" && (
          <button
            type="button"
            className="button small"
            onClick={() =>
              player.play([item.trackId!], 0, { key: `import:${item.batchId}`, label: "Import" })
            }
          >
            Play
          </button>
        )}
        {item.offered && item.url && !editable && (
          <button
            type="button"
            className="button small"
            title="The creator offers this download on the track’s page"
            onClick={() => open(item.url!)}
          >
            Get download
          </button>
        )}
      </span>
    </>
  );
}

function MatchButtons({ item }: { item: ImportItem }) {
  const set = (track: number | null) =>
    api.importSetMatch(item.id, track).then((next) => putItems(item.batchId, [next]));
  const find = () =>
    openDialog({
      type: "findSong",
      title: `Which song is “${item.title}”?`,
      query: item.title,
      run: set,
    });
  if (item.matchId === null) {
    return (
      <button type="button" className="button small" onClick={find}>
        Find my copy
      </button>
    );
  }
  return (
    <span className="match-buttons">
      {item.matchLevel === "check" && (
        <IconButton
          icon={Check}
          size={17}
          label="Yes, this is the same song"
          onClick={() => void attempt(set(item.matchId))}
        />
      )}
      <IconButton
        icon={X}
        size={17}
        label="Not the same song"
        onClick={() => void attempt(set(null))}
      />
    </span>
  );
}

function Status({ item }: { item: ImportItem }) {
  const match = useTrack(item.kind === "file" ? null : item.matchId);
  const { tone, label, note } = describe(item, match ? [match.title, match.artist].filter(Boolean).join(" – ") : null);
  return (
    <span className="import-state" data-tone={tone}>
      <strong>{label}</strong>
      {item.status === "working" && item.progress !== null ? (
        <span className="progress">
          <span style={{ width: `${item.progress * 100}%` }} />
        </span>
      ) : (
        note && <small title={note}>{note}</small>
      )}
    </span>
  );
}

function describe(
  item: ImportItem,
  match: string | null,
): { label: string; tone?: "good" | "warn" | "bad"; note: string | null } {
  const { note } = item;
  switch (item.status) {
    case "working":
      return {
        label:
          item.kind !== "download"
            ? "Importing…"
            : item.progress !== null
              ? `Downloading ${Math.round(item.progress * 100)}%`
              : "Downloading…",
        note,
      };
    case "added":
      return { label: item.kind === "download" ? "Downloaded" : "Added", tone: "good", note };
    case "matched":
      return { label: "On this PC", tone: "good", note: match };
    case "linked":
      if (item.matchLevel === "check") return { label: "Is this the same?", tone: "warn", note: match };
      return item.kind === "artist"
        ? { label: "Saved", note }
        : { label: "Imported", tone: "good", note: note ?? `Plays from ${SERVICES[item.service ?? "web"]}` };
    case "duplicate":
      return { label: "Skipped", note };
    case "failed":
      return { label: "Failed", tone: "bad", note };
  }
  if (item.kind === "file" || item.kind === "download") {
    if (isKnown(item)) return { label: "Already in library", note: match ?? note };
    return { label: item.kind === "file" ? "New" : "Can be downloaded", note };
  }
  if (item.kind === "artist") return { label: "Artist", note };
  if (item.matchId === null) {
    return { label: "New", note: note ?? `Plays from ${SERVICES[item.service ?? "web"]}` };
  }
  if (item.matchLevel === "check") return { label: "Is this the same?", tone: "warn", note: match };
  return { label: "On this PC", tone: "good", note: match };
}

/** Lists from elsewhere become a playlist, or update the one made before. */
function suggestedPlaylist({ options, origin, state, name, ...batch }: ImportBatch): Destination {
  if (options.playlist.type !== "none" || state !== "review") return options.playlist;
  if (!origin || origin.split(":")[1] === "artists") return options.playlist;
  return batch.earlierPlaylistId !== null
    ? { type: "existing", id: batch.earlierPlaylistId }
    : { type: "new", name };
}

function Footer({
  batch,
  picked,
  items,
}: {
  batch: ImportBatch;
  picked: ImportItem[];
  items: ImportItem[];
}) {
  const playlists = useLibrary((s) => s.playlists);
  const libraryPath = useSetting("libraryPath");
  const [options, setOptions] = useState<ImportOptions>(() => ({
    ...batch.options,
    playlist: suggestedPlaylist(batch),
  }));
  const [name, setName] = useState(batch.name);
  const patch = (change: Partial<ImportOptions>) => setOptions((o) => ({ ...o, ...change }));

  const files = items.some((i) => i.kind === "file" && canPick(i));
  const downloads = picked.some((i) => i.kind === "download");
  const songs = items.some((i) => i.kind !== "artist");
  const { playlist } = options;
  const earlier = playlists.find((p) => p.id === batch.earlierPlaylistId);
  const known = playlist.type !== "existing" || playlists.some((p) => p.id === playlist.id);

  const start = () => {
    const destination: Destination =
      playlist.type === "new" ? { type: "new", name: name.trim() } : known ? playlist : { type: "none" };
    void attempt(
      api.importStart(
        batch.id,
        picked.map((i) => i.id),
        { ...options, playlist: destination },
      ),
    );
  };

  return (
    <form
      className="import-footer"
      onSubmit={(event) => {
        event.preventDefault();
        start();
      }}
    >
      <div className="import-options">
        {files && (
          <label className="field">
            <span>Files</span>
            <select
              value={options.copy ? "copy" : "keep"}
              title={options.copy ? `Copies go to ${libraryPath}` : undefined}
              onChange={(event) => patch({ copy: event.target.value === "copy" })}
            >
              <option value="copy">Copy into my library</option>
              <option value="keep">Leave where they are</option>
            </select>
          </label>
        )}
        {songs && (
          <label className="field">
            <span>Playlist</span>
            <select
              value={playlist.type === "existing" ? (known ? playlist.id : "none") : playlist.type}
              onChange={({ target: { value } }) =>
                patch({
                  playlist:
                    value === "none"
                      ? { type: "none" }
                      : value === "new"
                        ? { type: "new", name }
                        : { type: "existing", id: Number(value) },
                })
              }
            >
              <option value="none">None</option>
              <option value="new">New playlist</option>
              {earlier && <option value={earlier.id}>Update “{earlier.name}”</option>}
              {playlists
                .filter((p) => p !== earlier)
                .map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
            </select>
          </label>
        )}
        {songs && playlist.type === "new" && (
          <label className="field">
            <span>Playlist name</span>
            <input value={name} maxLength={200} onChange={(event) => setName(event.target.value)} />
          </label>
        )}
        <div className="import-checks">
          {songs && (
            <label className="check">
              <input
                type="checkbox"
                checked={options.like}
                onChange={(event) => patch({ like: event.target.checked })}
              />
              Add to Liked Songs
            </label>
          )}
          {(files || items.some((i) => i.kind === "download")) && (
            <label className="check">
              <input
                type="checkbox"
                checked={options.skipDuplicates}
                onChange={(event) => patch({ skipDuplicates: event.target.checked })}
              />
              Skip duplicates
            </label>
          )}
          {files && batch.source === "folder" && !options.copy && (
            <label className="check">
              <input
                type="checkbox"
                checked={options.watch}
                onChange={(event) => patch({ watch: event.target.checked })}
              />
              Keep checking for new songs
            </label>
          )}
          {downloads && (
            <label className="check">
              <input
                type="checkbox"
                checked={options.rights}
                onChange={(event) => patch({ rights: event.target.checked })}
              />
              I’m allowed to download these files
            </label>
          )}
        </div>
      </div>
      <button
        type="submit"
        className="button primary"
        disabled={
          picked.length === 0 ||
          (downloads && !options.rights) ||
          (songs && playlist.type === "new" && !name.trim())
        }
      >
        {picked.length === items.length ? "Import all" : "Import selected"}
        {picked.length > 0 && ` (${picked.length.toLocaleString()})`}
      </button>
    </form>
  );
}
