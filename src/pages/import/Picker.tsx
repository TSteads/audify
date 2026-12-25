/** Ticking what to import, and following how it goes. */
import {
  CheckCircle2,
  CircleAlert,
  ExternalLink,
  Heart,
  ListMusic,
  LoaderCircle,
  Play,
  X,
} from "lucide-react";
import { type ReactNode, useState } from "react";

import { EmptyState, IconButton } from "../../components/controls";
import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { ImportBatch } from "../../lib/types";
import { isBusy, outcome, shareOf, useImports } from "../../state/imports";
import { navigate } from "../../state/nav";
import { player } from "../../state/player";
import { attempt } from "../../state/ui";
import { FilterField } from "../Library";
import { Cover, open } from "./parts";

export interface Choice {
  key: string;
  kind: "liked" | "playlist" | "likedPlaylist" | "songs" | "artists" | "downloads";
  name: string;
  detail: string;
  artworkUrl?: string | null;
  url?: string | null;
  /** Why it cannot be imported. */
  blocked?: string;
}

const SECTIONS: { title: string; kinds: Choice["kind"][] }[] = [
  { title: "Likes", kinds: ["liked"] },
  { title: "Playlists", kinds: ["playlist"] },
  { title: "Liked playlists", kinds: ["likedPlaylist"] },
  { title: "Songs", kinds: ["songs", "downloads"] },
  { title: "Artists", kinds: ["artists"] },
];

export function Picker({
  choices,
  site,
  options,
  onImport,
}: {
  choices: Choice[];
  /** Where a list's own page opens. */
  site?: string;
  /** Further settings, beside the import button. */
  options?: ReactNode;
  /** Starts the imports and returns their ids. */
  onImport: (keys: string[]) => Promise<void>;
}) {
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [filter, setFilter] = useState("");
  const [busy, setBusy] = useState(false);
  const possible = choices.filter((c) => !c.blocked);
  const picked = possible.filter((c) => chosen.has(c.key));
  const ofKind = (...kinds: Choice["kind"][]) => possible.filter((c) => kinds.includes(c.kind));
  const quick = [
    { label: "All", items: possible },
    { label: "Playlists", items: ofKind("playlist", "likedPlaylist") },
    { label: "Likes", items: ofKind("liked") },
  ].filter(({ items }) => items.length > 0);
  const isExactly = (items: Choice[]) =>
    items.length === picked.length && items.every((c) => chosen.has(c.key));

  const run = async () => {
    setBusy(true);
    await onImport(picked.map((c) => c.key));
    setBusy(false);
  };
  const wanted = filter.trim().toLowerCase();
  return (
    <>
      <div className="toolbar sticky">
        <button
          type="button"
          className="button primary"
          disabled={busy || picked.length === 0}
          onClick={() => void run()}
        >
          {picked.length === 0
            ? "Import"
            : picked.length === possible.length
              ? "Import all"
              : `Import ${picked.length === 1 ? "1 selected" : `${picked.length} selected`}`}
        </button>
        <div className="chips" role="group" aria-label="Select">
          {quick.map(({ label, items }) => (
            <button
              key={label}
              type="button"
              aria-pressed={isExactly(items)}
              onClick={() => setChosen(new Set(isExactly(items) ? [] : items.map((c) => c.key)))}
            >
              {label} <span>{items.length.toLocaleString()}</span>
            </button>
          ))}
        </div>
        <span className="spacer" />
        {options}
        {choices.length > 8 && <FilterField value={filter} onChange={setFilter} />}
      </div>
      {SECTIONS.map(({ title, kinds }) => {
        const shown = choices.filter(
          (c) => kinds.includes(c.kind) && c.name.toLowerCase().includes(wanted),
        );
        if (shown.length === 0) return null;
        return (
          <section key={title} className="remote-lists" aria-label={title}>
            <h2 className="section-title">{title}</h2>
            <div>
              {shown.map((choice) => (
                <label
                  key={choice.key}
                  className="remote-list"
                  data-blocked={Boolean(choice.blocked) || undefined}
                >
                  <input
                    type="checkbox"
                    disabled={Boolean(choice.blocked)}
                    checked={chosen.has(choice.key) && !choice.blocked}
                    onChange={() => {
                      const next = new Set(chosen);
                      if (!next.delete(choice.key)) next.add(choice.key);
                      setChosen(next);
                    }}
                  />
                  <Cover
                    url={choice.artworkUrl}
                    name={choice.name}
                    kind={
                      choice.kind === "liked"
                        ? "liked"
                        : choice.kind === "artists"
                          ? "artist"
                          : choice.kind === "songs" || choice.kind === "downloads"
                            ? "song"
                            : "playlist"
                    }
                  />
                  <span>
                    <strong title={choice.name}>{choice.name}</strong>
                    <small>{choice.blocked ?? choice.detail}</small>
                  </span>
                  {choice.url && site && (
                    <IconButton
                      icon={ExternalLink}
                      size={15}
                      label={`Open “${choice.name}” on ${site}`}
                      onClick={(event) => {
                        event.preventDefault();
                        open(choice.url!);
                      }}
                    />
                  )}
                </label>
              ))}
            </div>
          </section>
        );
      })}
      {choices.length === 0 && (
        <EmptyState icon={ListMusic} title="Nothing was found">
          There are no playlists or songs here.
        </EmptyState>
      )}
    </>
  );
}

/** What becomes of the lists that were ticked. */
export function Progress({ ids, onMore }: { ids: number[]; onMore: () => void }) {
  const batches = useImports((s) => s.batches);
  const shown = ids
    .map((id) => batches.find((b) => b.id === id))
    .filter((b): b is ImportBatch => b !== undefined);
  const busy = shown.filter(isBusy).length;
  return (
    <section className="import-running">
      <h2 className="section-title" role="status">
        {busy > 0
          ? `Importing… ${shown.length - busy} of ${count(shown.length, "list")} done`
          : "Import finished"}
      </h2>
      <ul>
        {shown.map((batch) => (
          <Running key={batch.id} batch={batch} />
        ))}
      </ul>
      {busy === 0 && (
        <button type="button" className="button" onClick={onMore}>
          Import more
        </button>
      )}
    </section>
  );
}

export function Running({
  batch,
  note,
  onClose,
}: {
  batch: ImportBatch;
  note?: string | null;
  onClose?: () => void;
}) {
  const busy = isBusy(batch);
  const steps = useImports((s) => s.steps[batch.id]);
  const share = shareOf(steps);
  const amount = steps ? ` ${steps.done.toLocaleString()} of ${steps.total.toLocaleString()}` : "…";
  const { like } = batch.options;
  const text = batch.error
    ? batch.error
    : batch.state === "reading"
      ? `Reading songs${amount}`
      : busy
        ? `Importing${amount}`
        : batch.state === "review"
          ? "Ready. Choose what to import."
          : outcome(batch) || "There are no songs in this list";
  return (
    <li>
      {busy ? (
        <LoaderCircle size={20} className="spinning" aria-hidden />
      ) : batch.error || batch.counts.failed ? (
        <CircleAlert size={20} data-tone="bad" aria-hidden />
      ) : (
        <CheckCircle2 size={20} data-tone="good" aria-hidden />
      )}
      <div>
        <strong>{batch.name}</strong>
        <small>{text}</small>
        {note && !busy && <small>{note}</small>}
        {busy && (
          <div className="progress" data-indeterminate={share === null || undefined}>
            <div style={share === null ? undefined : { width: `${share * 100}%` }} />
          </div>
        )}
      </div>
      {busy && share !== null && <span className="percent">{Math.round(share * 100)}%</span>}
      {!busy && (batch.counts.failed ?? 0) > 0 && (
        <button
          type="button"
          className="button small"
          onClick={() => void attempt(api.importRetry(batch.id))}
        >
          Try again
        </button>
      )}
      {!busy && <PlayAll batch={batch} />}
      {!busy && like && (
        <button type="button" className="button small" onClick={() => navigate({ page: "liked" })}>
          <Heart size={14} aria-hidden /> Liked Songs
        </button>
      )}
      {!busy && batch.playlistId !== null && (
        <button
          type="button"
          className="button small"
          onClick={() => navigate({ page: "playlist", id: batch.playlistId! })}
        >
          <ListMusic size={14} aria-hidden /> Open playlist
        </button>
      )}
      <button
        type="button"
        className="quiet-button"
        onClick={() => navigate({ page: "importBatch", id: batch.id })}
      >
        {batch.state === "review" ? "Choose" : "Details"}
      </button>
      {onClose && !busy && <IconButton icon={X} size={16} label="Close" onClick={onClose} />}
    </li>
  );
}

/** Plays what was imported, in the order of the original list. */
function PlayAll({ batch }: { batch: ImportBatch }) {
  const { added = 0, matched = 0, linked = 0, duplicate = 0 } = batch.counts;
  if (batch.origin?.includes(":artists:") || added + matched + linked + duplicate === 0) return null;
  const play = async () => {
    const items = await api.importItems(batch.id);
    const ids = items.flatMap((item) => item.trackId ?? []);
    player.play(ids, undefined, { key: `import:${batch.id}`, label: batch.name });
  };
  return (
    <button type="button" className="button small primary" onClick={() => void attempt(play())}>
      <Play size={14} fill="currentColor" aria-hidden /> Play
    </button>
  );
}
