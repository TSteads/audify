import { CircleCheck, Clock3, FolderOpen, HardDrive, Heart, Library, ListFilter, Music2, Shuffle, Sparkles } from "lucide-react";
import { type ReactNode, useDeferredValue, useState } from "react";

import type { Scroller } from "../App";
import { AlbumCard, ArtistCard, CardGrid, GenreCard } from "../components/Cards";
import { EmptyState, Loading, PlayButton } from "../components/controls";
import { serviceLabel, useSongService } from "../components/ServiceTabs";
import { type Column, TrackList } from "../components/TrackList";
import { api } from "../lib/api";
import { count, length } from "../lib/format";
import type { Sort, SortKey, TrackSource } from "../lib/types";
import { pickFiles, pickFolders } from "../state/importing";
import { type Topic, useQuery } from "../state/library";
import { type LibraryTab, navigate } from "../state/nav";
import { player, usePlayer } from "../state/player";
import { useSetting } from "../state/settings";
import { attempt } from "../state/ui";
import { ImportButtons } from "./import/From";

export function PageError({ message }: { message: string }) {
  return (
    <EmptyState icon={Music2} title="This could not be loaded">
      {message}
    </EmptyState>
  );
}

export function EmptyLibrary() {
  return (
    <>
      <ImportButtons />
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
    </>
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

/** As in `src-tauri/src/library/mod.rs`. */
const UNKNOWN_ARTIST = "Unknown artist";

export interface SortOption {
  label: string;
  /** Nothing for the natural order of the page. */
  sort: Sort | null;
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
  /** Orders to pick from a list, besides the column headings. */
  sorts?: SortOption[];
  /** Extra buttons beside play and shuffle. */
  tools?: ReactNode;
  /** Offers a tab for each music service, and remembers the choice by this name. */
  services?: string;
}

/** Play controls, a filter and the list, as used on most song pages. */
export function Songs(props: SongsProps) {
  const { source, contextKey, label, scroller, columns, numbered, empty, tools } = props;
  const { topics = ["tracks"], sortable = true, summary = true, sorts } = props;
  const [sort, setSort] = useState<Sort | null>(null);
  const [text, setText] = useState("");
  const filter = useDeferredValue(text.trim());
  const { service, tabs } = useSongService(props.services);
  const { data, error } = useQuery(
    JSON.stringify([source, sort, filter, service]),
    () => api.trackIds(source, sort, filter, service),
    topics,
  );
  // Keep showing the old list while a new order or filter loads.
  const [shown, setShown] = useState(data);
  if (data && data !== shown) setShown(data);

  const context = {
    key: service ? `${contextKey}@${service}` : contextKey,
    label: service ? `${label}, ${serviceLabel(service)}` : label,
  };
  const isCurrent = usePlayer((s) => s.context?.key === context.key && s.track !== null);
  const playing = usePlayer((s) => isCurrent && s.playing);

  if (error) return <PageError message={error} />;
  if (!shown) return <Loading />;
  if (shown.ids.length === 0 && !filter && Object.keys(shown.services).length === 0) {
    return <>{empty}</>;
  }
  return (
    <>
      {tabs(shown.services)}
      <div className="toolbar">
        <PlayButton
          playing={playing}
          disabled={shown.ids.length === 0}
          onClick={() =>
            isCurrent ? player.toggle() : player.play(shown.ids, undefined, context)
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
        {sorts && <SortSelect sorts={sorts} sort={sort} onSort={setSort} />}
      </div>
      {shown.ids.length === 0 ? (
        <EmptyState
          icon={ListFilter}
          title={filter ? "No matches" : `Nothing from ${serviceLabel(service ?? "")} here`}
        >
          {filter && `Nothing here matches “${filter}”.`}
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

function SortSelect({
  sorts,
  sort,
  onSort,
}: {
  sorts: SortOption[];
  sort: Sort | null;
  onSort: (sort: Sort | null) => void;
}) {
  const picked = sorts.findIndex((o) => o.sort?.key === sort?.key && o.sort?.desc === sort?.desc);
  return (
    <select
      className="select"
      aria-label="Sort by"
      value={picked}
      onChange={(event) => onSort(sorts[Number(event.target.value)].sort)}
    >
      {picked < 0 && <option value={-1}>Other</option>}
      {sorts.map((option, i) => (
        <option key={option.label} value={i}>
          {option.label}
        </option>
      ))}
    </select>
  );
}

/** The orders of a long list of songs. `first` names its natural one. */
function songSorts(first: string, skip?: SortKey): SortOption[] {
  const orders: { label: string; sort: Sort }[] = [
    { label: "Title", sort: { key: "title", desc: false } },
    { label: "Artist", sort: { key: "artist", desc: false } },
    { label: "Album", sort: { key: "album", desc: false } },
    { label: "Recently added", sort: { key: "addedAt", desc: true } },
    { label: "Oldest first", sort: { key: "addedAt", desc: false } },
    { label: "Most played", sort: { key: "playCount", desc: true } },
    { label: "Longest", sort: { key: "duration", desc: true } },
    { label: "Shortest", sort: { key: "duration", desc: false } },
  ];
  return [
    { label: first, sort: null },
    ...orders.filter((o) => o.sort.key !== skip || o.sort.desc !== (skip === "addedAt")),
  ];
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
          services="library"
          sorts={songSorts("Title", "title")}
          scroller={scroller}
          empty={<EmptyLibrary />}
        />
      )}
      {tab === "added" && (
        <Songs
          source={{ type: "recentlyAdded" }}
          contextKey="library:added"
          label="Recently added"
          services="library"
          sorts={songSorts("Recently added", "addedAt")}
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
  tabs,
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
  tabs?: ReactNode;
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
  if (!items) {
    return (
      <>
        {tabs}
        <Loading />
      </>
    );
  }
  if (items.length === 0) {
    return (
      <>
        {tabs}
        {empty}
      </>
    );
  }
  const query = text.trim().toLowerCase();
  const { compare } = orders[order];
  let shown = query ? items.filter((i) => matches(i).toLowerCase().includes(query)) : items;
  if (compare) shown = [...shown].sort(compare);
  return (
    <>
      {tabs}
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
  const { service, tabs } = useSongService("library");
  const { data, error } = useQuery(`albums:${service}`, () => api.albums(service), ["tracks"]);
  return (
    <Grid
      tabs={tabs()}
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
      empty={<NoGroups what="albums" service={service} />}
    />
  );
}

function Artists({ scroller }: { scroller: Scroller }) {
  const { service, tabs } = useSongService("library");
  const { data, error } = useQuery(
    `artists:${service}`,
    () => api.artists(service),
    ["tracks", "history"],
  );
  return (
    <Grid
      tabs={tabs()}
      items={data}
      error={error}
      noun="artist"
      matches={(a) => a.name}
      orders={[
        { label: "Name" },
        {
          label: "Most popular",
          // Songs without an artist are nobody's.
          compare: (a, b) =>
            Number(a.name === UNKNOWN_ARTIST) - Number(b.name === UNKNOWN_ARTIST) ||
            b.plays - a.plays ||
            b.seconds - a.seconds ||
            b.trackCount - a.trackCount,
        },
        { label: "Most songs", compare: (a, b) => b.trackCount - a.trackCount },
      ]}
      keyOf={(a) => a.id}
      render={(a) => <ArtistCard artist={a} plays />}
      scroller={scroller}
      empty={<EmptyLibrary />}
    />
  );
}

function Genres({ scroller }: { scroller: Scroller }) {
  const { service, tabs } = useSongService("library");
  const { data, error } = useQuery(`genres:${service}`, () => api.genres(service), ["tracks"]);
  return (
    <Grid
      tabs={tabs()}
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
      empty={<NoGroups what="genres" service={service} />}
    />
  );
}

function NoGroups({ what, service }: { what: string; service: string | null }) {
  const { data } = useQuery("stats", api.stats, ["tracks"]);
  if (!data) return <Loading />;
  if (data.tracks === 0) return <EmptyLibrary />;
  return (
    <EmptyState
      icon={Sparkles}
      title={service ? `No ${what} from ${serviceLabel(service)}` : `No ${what} yet`}
    >
      {service ? "These" : "Your"} songs don’t name any {what}. Select some songs and choose Edit to fill that in.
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
        services="recent"
        sorts={songSorts("Recently played")}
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
        services="liked"
        sorts={songSorts("Recently liked")}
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

/** Every music file on this PC, whether it was imported or downloaded. */
export function InstalledPage({ scroller }: { scroller: Scroller }) {
  const folder = useSetting("libraryPath");
  return (
    <>
      <PageBanner
        icon={<HardDrive size={26} />}
        title="Installed"
        text="The music files on this PC. They play without the internet."
      />
      <Songs
        source={{ type: "installed" }}
        contextKey="installed"
        label="Installed"
        sorts={songSorts("Recently added", "addedAt")}
        columns={["album", "added"]}
        scroller={scroller}
        tools={
          <button type="button" className="button" onClick={() => void attempt(api.openLibraryFolder())} title={folder}>
            <FolderOpen size={16} /> Open folder
          </button>
        }
        empty={
          <EmptyState
            icon={HardDrive}
            title="No music files yet"
            actions={
              <button type="button" className="button primary" onClick={() => void pickFiles()}>
                Choose files
              </button>
            }
          >
            MP3s and other music files you import or download are collected here.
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
