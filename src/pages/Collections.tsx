/** Pages about one album, artist, playlist or genre. */
import { Ellipsis, ListMusic, ListPlus, Music2, Pencil, Save, Shuffle, Tag, Users } from "lucide-react";
import { type ReactNode, useDeferredValue, useState } from "react";

import type { Scroller } from "../App";
import { ArtistLinks } from "../components/ArtistLinks";
import { Artwork, PlaylistArtwork } from "../components/Artwork";
import { AlbumCard, Shelf } from "../components/Cards";
import { EmptyState, IconButton, Loading, PlayButton } from "../components/controls";
import { albumMenu, collectionMenu, playlistMenu } from "../components/menus";
import { TrackList } from "../components/TrackList";
import { api } from "../lib/api";
import { count, length } from "../lib/format";
import type { Sort, SortKey } from "../lib/types";
import { usePlaylist, useQuery } from "../state/library";
import { navigate } from "../state/nav";
import { player, usePlayer } from "../state/player";
import { useSetting } from "../state/settings";
import { attempt, type MenuItem, openDialog, openMenuBelow } from "../state/ui";
import { FilterField, PageBanner, PageError, type SortOption, Songs } from "./Library";

/** A large header, tinted with a colour from the artwork. */
function Hero({
  kind,
  title,
  artwork,
  color,
  round,
  children,
}: {
  kind: string;
  title: ReactNode;
  artwork: ReactNode;
  color: string | null | undefined;
  round?: boolean;
  children: ReactNode;
}) {
  const tinted = useSetting("artworkColors");
  return (
    <header
      className="hero"
      data-round={round || undefined}
      style={{ "--tint": (tinted && color) || "transparent" } as React.CSSProperties}
    >
      <div className="hero-art">{artwork}</div>
      <div className="hero-text">
        <span className="hero-kind">{kind}</span>
        <h1>{title}</h1>
        <div className="hero-facts">{children}</div>
      </div>
    </header>
  );
}

export function NotFound({ what }: { what: string }) {
  return (
    <EmptyState icon={Music2} title={`This ${what} is no longer here`}>
      It may have been removed, or its songs were edited.
    </EmptyState>
  );
}

export function AlbumPage({ id, scroller }: { id: number; scroller: Scroller }) {
  const album = useQuery(`album:${id}`, () => api.album(id), ["tracks"]);
  if (album.error) return <PageError message={album.error} />;
  if (album.data === undefined) return <Loading />;
  if (album.data === null) return <NotFound what="album" />;
  const { title, artist, artists, year, artwork, color, trackCount, duration } = album.data;
  return (
    <>
      <Hero
        kind="Album"
        title={title}
        color={color}
        artwork={<Artwork id={artwork} name={title} kind="album" size="large" />}
      >
        <ArtistLinks artists={artists} name={artist} className="strong" />
        {year && <span>{year}</span>}
        <span>{count(trackCount, "song")}</span>
        <span>{length(duration)}</span>
      </Hero>
      <Songs
        source={{ type: "album", id }}
        contextKey={`album:${id}`}
        label={title}
        columns={["plays"]}
        topics={["tracks", "history"]}
        numbered
        sortable={false}
        summary={false}
        scroller={scroller}
        empty={<NotFound what="album" />}
        tools={
          <IconButton
            icon={Ellipsis}
            size={20}
            label="More options"
            onClick={(event) => openMenuBelow(event.currentTarget, albumMenu(album.data!))}
          />
        }
      />
    </>
  );
}

const ARTIST_SORTS: SortOption[] = [
  { label: "Most popular", sort: null },
  { label: "Title", sort: { key: "title", desc: false } },
  { label: "Album", sort: { key: "album", desc: false } },
  { label: "Recently added", sort: { key: "addedAt", desc: true } },
];

export function ArtistPage({ id, scroller }: { id: number; scroller: Scroller }) {
  const artist = useQuery(`artist:${id}`, () => api.artist(id), ["tracks", "history"]);
  const albums = useQuery(`artist-albums:${id}`, () => api.artistAlbums(id), ["tracks"]);
  if (artist.error) return <PageError message={artist.error} />;
  if (artist.data === undefined) return <Loading />;
  if (artist.data === null) return <NotFound what="artist" />;
  const { name, trackCount, albumCount, artwork, color, plays, seconds, divisible } = artist.data;
  const source = { type: "artist", id } as const;
  const split: MenuItem[] = divisible
    ? [
        { type: "separator" },
        {
          label: "Show as separate artists",
          icon: <Users size={16} />,
          run: () =>
            void attempt(
              api.splitArtist(id, true).then((first) => {
                if (first !== null) navigate({ page: "artist", id: first }, { replace: true });
              }),
            ),
        },
      ]
    : [];
  return (
    <>
      <Hero
        kind="Artist"
        title={name}
        color={color}
        round
        artwork={<Artwork id={artwork} name={name} kind="artist" size="large" round />}
      >
        <span>{count(trackCount, "song")}</span>
        {albumCount > 0 && <span>{count(albumCount, "album")}</span>}
        <span title="How often you played these songs in Audify">{count(plays, "play")}</span>
        {seconds >= 60 && <span>{length(seconds)} listened</span>}
      </Hero>
      {albums.data && albums.data.length > 0 && (
        <Shelf title="Albums">
          {albums.data.map((album) => (
            <AlbumCard key={album.id} album={album} showArtist={album.artistId !== id} />
          ))}
        </Shelf>
      )}
      <h2 className="section-title">Songs</h2>
      <Songs
        source={source}
        contextKey={`artist:${id}`}
        label={name}
        columns={["album", "plays"]}
        topics={["tracks", "history"]}
        sorts={ARTIST_SORTS}
        scroller={scroller}
        empty={<NotFound what="artist" />}
        tools={
          <IconButton
            icon={Ellipsis}
            size={20}
            label="More options"
            onClick={(event) =>
              openMenuBelow(event.currentTarget, [
                ...collectionMenu(source, `artist:${id}`, name),
                ...split,
              ])
            }
          />
        }
      />
    </>
  );
}

export function GenrePage({ name, scroller }: { name: string; scroller: Scroller }) {
  return (
    <>
      <PageBanner icon={<Tag size={26} />} title={name} />
      <Songs
        source={{ type: "genre", name }}
        contextKey={`genre:${name}`}
        label={name}
        scroller={scroller}
        empty={<NotFound what="genre" />}
      />
    </>
  );
}

const PLAYLIST_SORTS: { key: SortKey; label: string }[] = [
  { key: "default", label: "My order" },
  { key: "title", label: "Title" },
  { key: "artist", label: "Artist" },
  { key: "album", label: "Album" },
  { key: "addedAt", label: "Date added" },
];

export function PlaylistPage({ id, scroller }: { id: number; scroller: Scroller }) {
  const playlist = usePlaylist(id);
  const [sort, setSort] = useState<Sort | null>(null);
  const [text, setText] = useState("");
  const filter = useDeferredValue(text.trim());
  const { data, error } = useQuery(
    JSON.stringify(["playlist", id, sort, filter]),
    () => api.trackIds({ type: "playlist", id }, sort, filter),
    ["tracks", "playlists"],
  );
  const [shown, setShown] = useState(data);
  if (data && data !== shown) setShown(data);

  const key = `playlist:${id}`;
  const isCurrent = usePlayer((s) => s.context?.key === key && s.track !== null);
  const playing = usePlayer((s) => isCurrent && s.playing);

  if (!playlist) return <NotFound what="playlist" />;
  if (error) return <PageError message={error} />;
  const context = { key, label: playlist.name };
  const edit = () => openDialog({ type: "editPlaylist", playlist });
  const ids = shown?.ids ?? [];

  return (
    <>
      <Hero
        kind="Playlist"
        color={playlist.color}
        title={
          <button type="button" className="hero-edit" title="Edit details" onClick={edit}>
            {playlist.name}
          </button>
        }
        artwork={
          <button type="button" className="hero-art-button" aria-label="Edit playlist" onClick={edit}>
            <PlaylistArtwork playlist={playlist} size="large" />
            <span>
              <Pencil size={26} />
            </span>
          </button>
        }
      >
        {playlist.description && <p className="hero-description">{playlist.description}</p>}
        <span>{count(playlist.trackCount, "song")}</span>
        {playlist.duration > 0 && <span>{length(playlist.duration)}</span>}
      </Hero>

      <div className="toolbar">
        <PlayButton
          playing={playing}
          disabled={ids.length === 0}
          onClick={() => (isCurrent ? player.toggle() : player.play(ids, undefined, context))}
        />
        <button
          type="button"
          className="button"
          disabled={ids.length === 0}
          onClick={() => player.play(ids, undefined, context, true)}
        >
          <Shuffle size={16} /> Shuffle
        </button>
        <IconButton
          icon={Ellipsis}
          size={20}
          label="More options"
          onClick={(event) => openMenuBelow(event.currentTarget, playlistMenu(playlist))}
        />
        <span className="spacer" />
        {sort && !filter && shown?.entries && (
          <button
            type="button"
            className="quiet-button"
            title="Rearrange the playlist permanently"
            onClick={() =>
              void attempt(api.setPlaylistOrder(id, shown.entries!), "Playlist order saved").then(
                (ok) => ok && setSort(null),
              )
            }
          >
            <Save size={14} /> Keep this order
          </button>
        )}
        {playlist.trackCount > 0 && (
          <>
            <FilterField value={text} onChange={setText} />
            <select
              className="select"
              aria-label="Sort by"
              value={sort?.key ?? "default"}
              onChange={(event) => {
                const next = event.target.value as SortKey;
                setSort(next === "default" ? null : { key: next, desc: next === "addedAt" });
              }}
            >
              {PLAYLIST_SORTS.map((option) => (
                <option key={option.key} value={option.key}>
                  {option.label}
                </option>
              ))}
              {sort && !PLAYLIST_SORTS.some((o) => o.key === sort.key) && (
                <option value={sort.key}>Other</option>
              )}
            </select>
          </>
        )}
      </div>

      {!shown ? (
        <Loading />
      ) : ids.length > 0 ? (
        <TrackList
          ids={ids}
          entries={shown.entries}
          context={context}
          sort={sort}
          onSort={setSort}
          playlist={{ id, reorder: !sort && !filter }}
          scroller={scroller}
        />
      ) : filter ? (
        <EmptyState icon={ListMusic} title="No matches">
          Nothing in this playlist matches “{filter}”.
        </EmptyState>
      ) : (
        <EmptyState
          icon={ListPlus}
          title="This playlist is empty"
          actions={
            <button
              type="button"
              className="button primary"
              onClick={() => navigate({ page: "library", tab: "songs" })}
            >
              Browse your songs
            </button>
          }
        >
          Drag songs onto the playlist in the sidebar, or drop files from Explorer right here.
        </EmptyState>
      )}
    </>
  );
}
