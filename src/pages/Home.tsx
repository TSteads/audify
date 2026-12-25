import { Heart, Import, Sparkles } from "lucide-react";
import { useEffect, useMemo } from "react";

import type { Scroller } from "../App";
import { ArtistLinks } from "../components/ArtistLinks";
import { Artwork, PlaylistArtwork } from "../components/Artwork";
import { AlbumCard, ArtistCard, FolderCard, PlaylistCard, Shelf } from "../components/Cards";
import { CoverPlay, Equaliser, LikeButton, Loading, PlayButton } from "../components/controls";
import { playSource, songMenu } from "../components/menus";
import { api } from "../lib/api";
import { count, time } from "../lib/format";
import { inHours, wholeMinutes } from "../lib/recap";
import type { TrackSource } from "../lib/types";
import { startDrag } from "../state/drag";
import { useLibrary, useQuery, useTrack } from "../state/library";
import { navigate, type Route } from "../state/nav";
import { player, usePlayer } from "../state/player";
import { useSetting } from "../state/settings";
import { openMenu, toastError } from "../state/ui";
import { announceWrapped, ENOUGH_SONGS, openWrapped, wrappedYear } from "../state/wrapped";
import { ImportButtons } from "./import/From";
import { EmptyLibrary, PageError } from "./Library";

export const HOME_SECTIONS = [
  { id: "wrapped", label: "Wrapped, in December and January" },
  { id: "import", label: "Import buttons" },
  { id: "quick", label: "Quick access" },
  { id: "recent", label: "Recently played" },
  { id: "favourites", label: "Your favourite tracks" },
  { id: "added", label: "Recently added" },
  { id: "playlists", label: "Your playlists" },
  { id: "albums", label: "Your albums" },
  { id: "artists", label: "Artists" },
  { id: "folders", label: "Folders" },
];

function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return "Up late";
  if (hour < 12) return "Good morning";
  return hour < 18 ? "Good afternoon" : "Good evening";
}

/** Fisher-Yates with a fixed seed, so the page does not reshuffle constantly. */
function shuffled<T>(items: T[], seed: number): T[] {
  const result = [...items];
  let state = seed;
  for (let i = result.length - 1; i > 0; i--) {
    state = (state * 1103515245 + 12345) & 0x7fffffff;
    const j = state % (i + 1);
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

export function HomePage({ scroller: _ }: { scroller: Scroller }) {
  const hidden = useSetting("hiddenHome");
  const { playlists, folders } = useLibrary();
  const stats = useQuery("stats", api.stats, ["tracks", "liked"]);
  const recent = useQuery(
    "home-recent",
    () => api.trackIds({ type: "recentlyPlayed" }),
    ["tracks", "history"],
  );
  const favourites = useQuery(
    "home-favourites",
    async () => {
      const liked = await api.trackIds({ type: "liked" }, { key: "playCount", desc: true });
      return liked.ids.slice(0, 8);
    },
    ["tracks", "liked"],
  );
  const added = useQuery("home-added", () => api.recentAlbums(12), ["tracks"]);
  const albums = useQuery("albums", () => api.albums(), ["tracks"]);
  const artists = useQuery("artists", () => api.artists(), ["tracks"]);

  // A different selection of albums each day.
  const albumPick = useMemo(
    () => shuffled(albums.data ?? [], Math.floor(Date.now() / 86_400_000)).slice(0, 12),
    [albums.data],
  );
  const artistPick = useMemo(
    () => [...(artists.data ?? [])].sort((a, b) => b.trackCount - a.trackCount).slice(0, 12),
    [artists.data],
  );

  const error = stats.error ?? recent.error ?? albums.error;
  if (error) return <PageError message={error} />;
  if (!stats.data) return <Loading />;
  if (stats.data.tracks === 0) {
    return (
      <div className="home">
        <h1 className="greeting">{greeting()}</h1>
        <EmptyLibrary />
      </div>
    );
  }

  const show = (id: string) => !hidden.includes(id);
  const newest = [...playlists].sort((a, b) => b.updatedAt - a.updatedAt);
  const recentIds = recent.data?.ids.slice(0, 14) ?? [];

  return (
    <div className="home">
      {show("wrapped") && <WrappedBlock />}
      <h1 className="greeting">{greeting()}</h1>

      {show("import") && <ImportButtons />}

      {show("quick") && (
        <div className="tiles">
          <Tile
            route={{ page: "liked" }}
            source={stats.data.liked > 0 ? { type: "liked" } : undefined}
            label="Liked Songs"
            artwork={
              <div className="artwork artwork-blank" data-kind="liked">
                <Heart fill="currentColor" />
              </div>
            }
          />
          {newest.slice(0, 4).map((playlist) => (
            <Tile
              key={playlist.id}
              route={{ page: "playlist", id: playlist.id }}
              source={playlist.trackCount ? { type: "playlist", id: playlist.id } : undefined}
              label={playlist.name}
              artwork={<PlaylistArtwork playlist={playlist} />}
            />
          ))}
          <Tile
            route={{ page: "library", tab: "added" }}
            source={{ type: "recentlyAdded" }}
            label="Recently added"
            artwork={
              <div className="artwork artwork-blank" style={{ "--hue": 205 } as React.CSSProperties}>
                <Import />
              </div>
            }
          />
        </div>
      )}

      {show("recent") && recentIds.length > 0 && (
        <Shelf title="Recently played" onMore={() => navigate({ page: "recent" })}>
          {recentIds.map((id, index) => (
            <SongCard key={id} id={id} ids={recentIds} index={index} />
          ))}
        </Shelf>
      )}

      {show("favourites") && favourites.data && favourites.data.length > 0 && (
        <section className="shelf">
          <header className="shelf-head">
            <h2>Your favourite tracks</h2>
            <button type="button" className="quiet-button" onClick={() => navigate({ page: "liked" })}>
              Show all
            </button>
          </header>
          <div className="song-columns">
            {favourites.data.map((id, index) => (
              <SongLine key={id} id={id} ids={favourites.data!} index={index} />
            ))}
          </div>
        </section>
      )}

      {show("added") && added.data && added.data.length > 0 && (
        <Shelf title="Recently added" onMore={() => navigate({ page: "library", tab: "added" })}>
          {added.data.map((album) => (
            <AlbumCard key={album.id} album={album} />
          ))}
        </Shelf>
      )}

      {show("playlists") && newest.length > 0 && (
        <Shelf title="Your playlists" onMore={() => navigate({ page: "playlists" })}>
          {newest.slice(0, 12).map((playlist) => (
            <PlaylistCard key={playlist.id} playlist={playlist} />
          ))}
        </Shelf>
      )}

      {/* With only a few albums this would repeat "Recently added". */}
      {show("albums") && albumPick.length > 0 && (!show("added") || (albums.data?.length ?? 0) > 6) && (
        <Shelf title="From your albums" onMore={() => navigate({ page: "library", tab: "albums" })}>
          {albumPick.map((album) => (
            <AlbumCard key={album.id} album={album} />
          ))}
        </Shelf>
      )}

      {show("artists") && artistPick.length > 0 && (
        <Shelf title="Artists" onMore={() => navigate({ page: "library", tab: "artists" })}>
          {artistPick.map((artist) => (
            <ArtistCard key={artist.id} artist={artist} />
          ))}
        </Shelf>
      )}

      {show("folders") && folders.length > 0 && (
        <Shelf title="Folders" onMore={() => navigate({ page: "folders" })}>
          {folders
            .filter((f) => f.parentId === null)
            .map((folder) => (
              <FolderCard key={folder.id} folder={folder} />
            ))}
        </Shelf>
      )}
    </div>
  );
}

/** The look back on the year, while it is out. */
function WrappedBlock() {
  const year = wrappedYear();
  const { data: recap } = useQuery(
    `recap:${year}`,
    async () => (year === null ? null : await api.recap(year)),
    ["history", "tracks"],
  );
  const covers = useSetting("onlineCovers");
  const ready = !!recap && recap.songs >= ENOUGH_SONGS;
  useEffect(() => {
    if (ready) void announceWrapped();
  }, [ready, covers]);
  if (!recap) return null;
  const song = recap.topSongs[0];
  const missing = ENOUGH_SONGS - recap.songs;
  return (
    <section className="wrapped-block" data-waiting={!ready || undefined}>
      <div>
        <h2>Your {recap.year} Wrapped {ready ? "is here" : "is almost ready"}</h2>
        <p>
          {ready
            ? `${inHours(recap.seconds)} of music. Your most played song: “${song.name}” by ${song.by}.`
            : `Listen to ${count(missing, "more song")} to see your most played songs, artists and listening time.`}
        </p>
        {ready && (
          <button type="button" className="button" onClick={() => void openWrapped(recap.year)}>
            <Sparkles size={16} /> Open my Wrapped
          </button>
        )}
      </div>
      {ready && (
        <div className="wrapped-minutes" aria-hidden>
          <strong>{wholeMinutes(recap.seconds).toLocaleString()}</strong>
          minutes
        </div>
      )}
      {ready && (
        <Artwork id={song.artwork} name={song.name} kind="song" size="large" />
      )}
    </section>
  );
}

function Tile({
  route,
  source,
  label,
  artwork,
}: {
  route: Route;
  source?: TrackSource;
  label: string;
  artwork: React.ReactNode;
}) {
  const key =
    route.page === "library" ? `library:${route.tab}` : "id" in route ? `${route.page}:${route.id}` : route.page;
  const isCurrent = usePlayer((s) => s.context?.key === key && s.track !== null);
  const playing = usePlayer((s) => isCurrent && s.playing);
  return (
    <div className="tile" data-current={isCurrent || undefined}>
      {artwork}
      <button type="button" className="tile-link" onClick={() => navigate(route)}>
        {label}
      </button>
      {source && (
        <div className="tile-play" data-visible={playing || undefined}>
          <PlayButton
            playing={playing}
            size={36}
            label={`Play ${label}`}
            onClick={() => (isCurrent ? player.toggle() : void playSource(source, key, label))}
          />
        </div>
      )}
    </div>
  );
}

const HOME_CONTEXT = { key: "home", label: "Home" };

function useSong(id: number, ids: number[], index: number) {
  const track = useTrack(id);
  const current = usePlayer((s) => s.track?.id === id);
  const playing = usePlayer((s) => current && s.playing);
  const play = () => (current ? player.toggle() : player.play(ids, index, HOME_CONTEXT));
  const events = {
    onContextMenu: (event: React.MouseEvent) => {
      event.preventDefault();
      const at = { clientX: event.clientX, clientY: event.clientY };
      songMenu([id]).then((items) => openMenu(at, items), toastError);
    },
    onPointerDown: (event: React.PointerEvent) =>
      startDrag(
        event,
        () => ({ type: "tracks", ids: [id], label: track?.title ?? "Song" }),
        ".play-button, .cover-play, .like-button",
      ),
  };
  return { track, current, playing, play, events };
}

function SongCard({ id, ids, index }: { id: number; ids: number[]; index: number }) {
  const { track, current, playing, play, events } = useSong(id, ids, index);
  if (!track) return <div className="card" />;
  return (
    <div className="card" data-current={current || undefined} {...events}>
      <div className="card-art">
        <Artwork id={track.artwork} name={track.album ?? track.title} kind="song" size="large" />
        <div className="card-play" data-visible={playing || undefined}>
          <PlayButton playing={playing} size={44} label={`Play ${track.title}`} onClick={play} />
        </div>
      </div>
      <button type="button" className="card-title" title={track.title} onClick={play}>
        {track.title}
      </button>
      <div className="card-subtitle">
        <ArtistLinks artists={track.artists} name={track.artist} />
      </div>
    </div>
  );
}

function SongLine({ id, ids, index }: { id: number; ids: number[]; index: number }) {
  const { track, current, playing, play, events } = useSong(id, ids, index);
  if (!track) return <div className="song-line" />;
  return (
    <div className="song-line" data-current={current || undefined} {...events}>
      <span className="cover">
        <Artwork id={track.artwork} name={track.album ?? track.title} kind="song" />
        <CoverPlay playing={playing} title={track.title} onClick={play} />
      </span>
      <button type="button" className="song-line-link" onClick={play} aria-label={`Play ${track.title}`}>
        <span className="track-title">{track.title}</span>
        <span className="track-artist">{track.artist}</span>
      </button>
      {current && <Equaliser playing={playing} />}
      <LikeButton id={id} liked={track.liked} size={16} />
      <span className="track-time">{track.duration > 0 && time(track.duration)}</span>
    </div>
  );
}
