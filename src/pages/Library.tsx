import { CircleCheck, Clock3, Heart, Library, ListFilter, Music2, Shuffle, Sparkles } from "lucide-react";
import { type ReactNode, useDeferredValue, useState } from "react";

import type { Scroller } from "../App";
import { AlbumCard, ArtistCard, CardGrid, GenreCard } from "../components/Cards";
import { EmptyState, Loading, PlayButton } from "../components/controls";
import { type Column, TrackList } from "../components/TrackList";
import { api } from "../lib/api";
import { count, length } from "../lib/format";
import type { Sort, TrackSource } from "../lib/types";
import { pickFiles, pickFolders } from "../state/importing";
import { type Topic, useQuery } from "../state/library";
import { type LibraryTab, navigate } from "../state/nav";
import { player, usePlayer } from "../state/player";

export function PageError({ message }: { message: string }) {
  return (
    <EmptyState icon={Music2} title="This could not be loaded">
      {message}
    </EmptyState>
  );
}

export function EmptyLibrary() {
  return (
    <EmptyState
      icon={Library}
      title="Bring in your music"
      actions={
        <>
          <button type="button" className="button primary" onClick={() => void pickFolders()}>
            Choose folders
          </button>
          <button type="button" className="button" onClick={() => void pickFiles()}>
            Choose files
          </button>
        </>
      }
    >
      Import MP3, FLAC, M4A, OGG, WAV and more, or drag files and folders anywhere into this window.
      Nothing leaves your computer.
    </EmptyState>
  );
}

export function FilterField({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <div className="filter-field">
      <ListFilter size={15} aria-hidden />
      <input
        value={value}
        placeholder="Filter"
        aria-label="Filter this list"
        spellCheck={false}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => event.key === "Escape" && onChange("")}
      />
    </div>
  );
}

interface SongsProps {
  source: TrackSource;
  contextKey: string;
  label: string;
  scroller: Scroller;
  columns?: Column[];
  topics?: Topic[];
  numbered?: boolean;
  sortable?: boolean;
  empty: ReactNode;
  /** Off where the page header already gives the number and length. */
  summary?: boolean;
  /** Extra buttons beside play and shuffle. */
  tools?: ReactNode;
}

/** Play controls, a filter and the list, as used on most song pages. */
export function Songs(props: SongsProps) {
  const { source, contextKey, label, scroller, columns, numbered, empty, tools } = props;
  const { topics = ["tracks"], sortable = true, summary = true } = props;
  const [sort, setSort] = useState<Sort | null>(null);
  const [text, setText] = useState("");
  const filter = useDeferredValue(text.trim());
  const { data, error } = useQuery(
    JSON.stringify([source, sort, filter]),
    () => api.trackIds(source, sort, filter),
    topics,
  );
  // Keep showing the old list while a new order or filter loads.
  const [shown, setShown] = useState(data);
  if (data && data !== shown) setShown(data);

  const isCurrent = usePlayer((s) => s.context?.key === contextKey && s.track !== null);
  const playing = usePlayer((s) => isCurrent && s.playing);

  if (error) return <PageError message={error} />;
  if (!shown) return <Loading />;
  if (shown.ids.length === 0 && !filter) return <>{empty}</>;
  const context = { key: contextKey, label };
  return (
    <>
      <div className="toolbar">
        <PlayButton
          playing={playing}
          disabled={shown.ids.length === 0}
          onClick={() =>
            isCurrent ? player.toggle() : player.play(shown.ids, 0, context, false)
          }
        />
        <button
          type="button"
          className="button"
          disabled={shown.ids.length === 0}
          onClick={() => player.play(shown.ids, undefined, context, true)}
        >
          <Shuffle size={16} /> Shuffle
        </button>
        {tools}
        <span className="spacer" />
        {summary && (
          <span className="toolbar-note">
            {count(shown.ids.length, "song")}, {length(shown.duration)}
          </span>
        )}
        <FilterField value={text} onChange={setText} />
      </div>
      {shown.ids.length === 0 ? (
        <EmptyState icon={ListFilter} title="No matches">
          Nothing here matches “{filter}”.
        </EmptyState>
      ) : (
        <TrackList
          ids={shown.ids}
          context={context}
          columns={columns}
          numbered={numbered}
          sort={sort}
          onSort={sortable ? setSort : undefined}
          scroller={scroller}
        />
      )}
    </>
  );
}

const TABS: { id: LibraryTab; label: string }[] = [
  { id: "songs", label: "Songs" },
  { id: "albums", label: "Albums" },
  { id: "artists", label: "Artists" },
  { id: "genres", label: "Genres" },
  { id: "added", label: "Recently added" },
];

export function LibraryPage({ tab, scroller }: { tab: LibraryTab; scroller: Scroller }) {
  return (
    <>
      <header className="page-head">
        <h1>Your Library</h1>
        <div className="tabs" role="tablist">
          {TABS.map(({ id, label }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={id === tab}
              onClick={() => navigate({ page: "library", tab: id }, { replace: true })}
            >
              {label}
            </button>
          ))}
        </div>
      </header>
      {tab === "songs" && (
        <Songs
          source={{ type: "all" }}
          contextKey="library:songs"
          label="Your Library"
          scroller={scroller}
          empty={<EmptyLibrary />}
        />
      )}
      {tab === "added" && (
        <Songs
          source={{ type: "recentlyAdded" }}
          contextKey="library:added"
          label="Recently added"
          scroller={scroller}
          empty={<EmptyLibrary />}
        />
      )}
      {tab === "albums" && <Albums scroller={scroller} />}
      {tab === "artists" && <Artists scroller={scroller} />}
      {tab === "genres" && <Genres scroller={scroller} />}
    </>
  );
}

/** A filterable, sortable grid. */
function Grid<T>({
  items,
  error,
  noun,
  matches,
  orders,
  render,
  keyOf,
  scroller,
  empty,
}: {
  items: T[] | undefined;
  error: string | null;
  noun: string;
  matches: (item: T) => string;
  orders: { label: string; compare?: (a: T, b: T) => number }[];
  render: (item: T) => ReactNode;
  keyOf: (item: T) => string | number;
  scroller: Scroller;
  empty: ReactNode;
}) {
  const [text, setText] = useState("");
  const [order, setOrder] = useState(0);
  if (error) return <PageError message={error} />;
  if (!items) return <Loading />;
  if (items.length === 0) return <>{empty}</>;
  const query = text.trim().toLowerCase();
  const { compare } = orders[order];
  let shown = query ? items.filter((i) => matches(i).toLowerCase().includes(query)) : items;
  if (compare) shown = [...shown].sort(compare);
  return (
    <>
      <div className="toolbar">
        <span className="toolbar-note">{count(shown.length, noun)}</span>
        <span className="spacer" />
        <FilterField value={text} onChange={setText} />
        <select
          className="select"
          aria-label="Sort by"
          value={order}
          onChange={(event) => setOrder(Number(event.target.value))}
        >
          {orders.map((o, i) => (
            <option key={o.label} value={i}>
              {o.label}
            </option>
          ))}
        </select>
      </div>
      <CardGrid items={shown} keyOf={keyOf} render={render} scroller={scroller} />
    </>
  );
}

function Albums({ scroller }: { scroller: Scroller }) {
  const { data, error } = useQuery("albums", api.albums, ["tracks"]);
  return (
    <Grid
      items={data}
      error={error}
      noun="album"
      matches={(a) => `${a.title} ${a.artist}`}
      orders={[
        { label: "Title" },
        { label: "Artist", compare: (a, b) => a.artist.localeCompare(b.artist) || (a.year ?? 0) - (b.year ?? 0) },
        { label: "Newest first", compare: (a, b) => (b.year ?? 0) - (a.year ?? 0) },
        { label: "Recently added", compare: (a, b) => b.addedAt - a.addedAt },
      ]}
      keyOf={(a) => a.id}
      render={(a) => <AlbumCard album={a} />}
      scroller={scroller}
      empty={<NoGroups what="albums" />}
    />
  );
}

function Artists({ scroller }: { scroller: Scroller }) {
  const { data, error } = useQuery("artists", api.artists, ["tracks"]);
  return (
    <Grid
      items={data}
      error={error}
      noun="artist"
      matches={(a) => a.name}
      orders={[
        { label: "Name" },
        { label: "Most songs", compare: (a, b) => b.trackCount - a.trackCount },
      ]}
      keyOf={(a) => a.id}
      render={(a) => <ArtistCard artist={a} />}
      scroller={scroller}
      empty={<EmptyLibrary />}
    />
  );
}

function Genres({ scroller }: { scroller: Scroller }) {
  const { data, error } = useQuery("genres", api.genres, ["tracks"]);
  return (
    <Grid
      items={data}
      error={error}
      noun="genre"
      matches={(g) => g.name}
      orders={[
        { label: "Name" },
        { label: "Most songs", compare: (a, b) => b.trackCount - a.trackCount },
      ]}
      keyOf={(g) => g.name}
      render={(g) => <GenreCard genre={g} />}
      scroller={scroller}
      empty={<NoGroups what="genres" />}
    />
  );
}

function NoGroups({ what }: { what: string }) {
  const { data } = useQuery("stats", api.stats, ["tracks"]);
  if (!data) return <Loading />;
  if (data.tracks === 0) return <EmptyLibrary />;
  return (
    <EmptyState icon={Sparkles} title={`No ${what} yet`}>
      Your songs don’t name any {what}. Select some songs and choose Edit to fill that in.
    </EmptyState>
  );
}

export function PageBanner({
  icon,
  title,
  text,
}: {
  icon: ReactNode;
  title: string;
  text?: ReactNode;
}) {
  return (
    <header className="page-head with-icon">
      <span className="page-icon">{icon}</span>
      <div>
        <h1>{title}</h1>
        {text && <p>{text}</p>}
      </div>
    </header>
  );
}

export function RecentPage({ scroller }: { scroller: Scroller }) {
  return (
    <>
      <PageBanner icon={<Clock3 size={26} />} title="Recently Played" />
      <Songs
        source={{ type: "recentlyPlayed" }}
        contextKey="recent"
        label="Recently Played"
        columns={["album", "played", "plays"]}
        topics={["tracks", "history"]}
        scroller={scroller}
        empty={
          <EmptyState icon={Clock3} title="Nothing played yet">
            Songs you listen to show up here.
          </EmptyState>
        }
      />
    </>
  );
}

export function LikedPage({ scroller }: { scroller: Scroller }) {
  return (
    <>
      <PageBanner icon={<Heart size={26} fill="currentColor" />} title="Liked Songs" />
      <Songs
        source={{ type: "liked" }}
        contextKey="liked"
        label="Liked Songs"
        topics={["tracks", "liked"]}
        scroller={scroller}
        empty={
          <EmptyState icon={Heart} title="No liked songs yet">
            Select the heart next to a song to keep it here.
          </EmptyState>
        }
      />
    </>
  );
}

export function MissingPage({ scroller }: { scroller: Scroller }) {
  return (
    <>
      <PageBanner
        icon={<Music2 size={26} />}
        title="Missing files"
        text="These files were moved, renamed or deleted, or their drive is not connected. Right-click a song to find its file or to remove it."
      />
      <Songs
        source={{ type: "missing" }}
        contextKey="missing"
        label="Missing files"
        scroller={scroller}
        empty={
          <EmptyState icon={CircleCheck} title="Every file is in place">
            No songs in your library are missing.
          </EmptyState>
        }
      />
    </>
  );
}
