import { Search } from "lucide-react";
import { type ReactNode, useDeferredValue, useState } from "react";

import type { Scroller } from "../App";
import { AlbumCard, ArtistCard, CardGrid, GenreCard, PlaylistCard, Shelf } from "../components/Cards";
import { EmptyState, Loading } from "../components/controls";
import { TrackList } from "../components/TrackList";
import { api } from "../lib/api";
import type { SearchResults, Sort, SortKey } from "../lib/types";
import { useLibrary, useQuery } from "../state/library";
import { EmptyLibrary, PageError } from "./Library";

type Filter = "all" | "songs" | "artists" | "albums" | "playlists" | "genres";

const SORTS: { key: SortKey; label: string }[] = [
  { key: "default", label: "Best match" },
  { key: "title", label: "Title" },
  { key: "artist", label: "Artist" },
  { key: "album", label: "Album" },
  { key: "addedAt", label: "Recently added" },
  { key: "playCount", label: "Most played" },
];

export function SearchPage({ query, scroller }: { query: string; scroller: Scroller }) {
  const text = useDeferredValue(query.trim());
  const [filter, setFilter] = useState<Filter>("all");
  const [sort, setSort] = useState<Sort | null>(null);
  const { data, error } = useQuery(
    JSON.stringify([text, sort]),
    () => (text ? api.search(text, sort) : Promise.resolve(null)),
    ["tracks", "playlists"],
  );
  // Results stay in place while the next letter is being searched.
  const [shown, setShown] = useState<SearchResults | null>(null);
  if (data && data !== shown) setShown(data);

  if (error) return <PageError message={error} />;
  if (!text) return <Browse scroller={scroller} />;
  if (!shown) return <Loading />;
  return (
    <Results
      results={shown}
      query={text}
      filter={filter}
      onFilter={setFilter}
      sort={sort}
      onSort={setSort}
      scroller={scroller}
    />
  );
}

/** Before anything is typed: a way in through genres. */
function Browse({ scroller }: { scroller: Scroller }) {
  const stats = useQuery("stats", api.stats, ["tracks"]);
  const genres = useQuery("genres", () => api.genres(), ["tracks"]);
  if (!stats.data || !genres.data) return <Loading />;
  if (stats.data.tracks === 0) return <EmptyLibrary />;
  if (genres.data.length === 0) {
    return (
      <EmptyState icon={Search} title="Search your library">
        Find songs, artists, albums, genres and playlists.
      </EmptyState>
    );
  }
  return (
    <>
      <header className="page-head">
        <h1>Browse by genre</h1>
      </header>
      <CardGrid
        items={genres.data}
        keyOf={(g) => g.name}
        render={(g) => <GenreCard genre={g} />}
        scroller={scroller}
      />
    </>
  );
}

function Results({
  results,
  query,
  filter,
  onFilter,
  sort,
  onSort,
  scroller,
}: {
  results: SearchResults;
  query: string;
  filter: Filter;
  onFilter: (filter: Filter) => void;
  sort: Sort | null;
  onSort: (sort: Sort | null) => void;
  scroller: Scroller;
}) {
  const allPlaylists = useLibrary((s) => s.playlists);
  const { songs, artists, albums, genres } = results;
  const playlists = results.playlists.flatMap((id) => allPlaylists.find((p) => p.id === id) ?? []);

  const filters: { id: Filter; label: string; count: number }[] = [
    { id: "songs", label: "Songs", count: songs.ids.length },
    { id: "artists", label: "Artists", count: artists.length },
    { id: "albums", label: "Albums", count: albums.length },
    { id: "playlists", label: "Playlists", count: playlists.length },
    { id: "genres", label: "Genres", count: genres.length },
  ];
  const total = filters.reduce((sum, f) => sum + f.count, 0);
  const show = (id: Filter) => filter === "all" || filter === id;

  const group = <T,>(
    id: Filter,
    title: string,
    items: T[],
    keyOf: (item: T) => string | number,
    render: (item: T) => ReactNode,
  ) => {
    if (!show(id) || items.length === 0) return null;
    if (filter === id) {
      return <CardGrid items={items} keyOf={keyOf} render={render} scroller={scroller} />;
    }
    return (
      <Shelf title={title} onMore={items.length > 6 ? () => onFilter(id) : undefined}>
        {items.slice(0, 12).map((item) => (
          <div key={keyOf(item)}>{render(item)}</div>
        ))}
      </Shelf>
    );
  };

  const nothing = total === 0 || (filter !== "all" && !filters.find((f) => f.id === filter)?.count);
  return (
    <>
      <div className="toolbar search-tools">
        <div className="chips" role="group" aria-label="Show">
          <button type="button" aria-pressed={filter === "all"} onClick={() => onFilter("all")}>
            All
          </button>
          {filters.map((f) => (
            <button
              key={f.id}
              type="button"
              aria-pressed={filter === f.id}
              disabled={f.count === 0 && filter !== f.id}
              onClick={() => onFilter(f.id)}
            >
              {f.label} <span>{f.count.toLocaleString()}</span>
            </button>
          ))}
        </div>
        <span className="spacer" />
        {show("songs") && songs.ids.length > 1 && (
          <select
            className="select"
            aria-label="Sort songs by"
            value={sort?.key ?? "default"}
            onChange={(event) => {
              const key = event.target.value as SortKey;
              const desc = key === "addedAt" || key === "playCount";
              onSort(key === "default" ? null : { key, desc });
            }}
          >
            {SORTS.map((s) => (
              <option key={s.key} value={s.key}>
                {s.label}
              </option>
            ))}
          </select>
        )}
      </div>
      {nothing ? (
        <EmptyState icon={Search} title={`Nothing found for “${query}”`}>
          Check the spelling, or try fewer words.
        </EmptyState>
      ) : (
        <>
          {group("artists", "Artists", artists, (a) => a.id, (a) => <ArtistCard artist={a} />)}
          {group("albums", "Albums", albums, (a) => a.id, (a) => <AlbumCard album={a} />)}
          {group("playlists", "Playlists", playlists, (p) => p.id, (p) => <PlaylistCard playlist={p} />)}
          {group("genres", "Genres", genres, (g) => g.name, (g) => <GenreCard genre={g} />)}
          {show("songs") && songs.ids.length > 0 && (
            <>
              {filter === "all" && <h2 className="section-title">Songs</h2>}
              <TrackList
                ids={songs.ids}
                context={{ key: "search", label: `Search: ${query}` }}
                scroller={scroller}
              />
            </>
          )}
        </>
      )}
    </>
  );
}
