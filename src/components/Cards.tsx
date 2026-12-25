/** Square cards for albums, artists, playlists, genres and folders. */
import { useVirtualizer } from "@tanstack/react-virtual";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";

import { api } from "../lib/api";
import { count } from "../lib/format";
import type { Album, Artist, Folder, Genre, Playlist, TrackSource } from "../lib/types";
import { type DropPlace, type DragPayload, startDrag, useDropTarget } from "../state/drag";
import { useLibrary, useQuery } from "../state/library";
import { navigate, type Route, routeKey } from "../state/nav";
import { player, usePlayer } from "../state/player";
import { attempt, type MenuItem, openMenu } from "../state/ui";
import { Artwork, PlaylistArtwork } from "./Artwork";
import { IconButton, PlayButton } from "./controls";
import {
  addToPlaylist,
  albumMenu,
  collectionMenu,
  folderMenu,
  playlistMenu,
  playSource,
} from "./menus";

interface CardProps {
  route: Route;
  title: string;
  subtitle: ReactNode;
  artwork: ReactNode;
  round?: boolean;
  source?: TrackSource;
  menu: () => MenuItem[];
  drag?: () => DragPayload;
  accepts?: (payload: DragPayload) => DropPlace[];
  onDrop?: (payload: DragPayload, place: DropPlace) => void;
}

function Card({ route, title, subtitle, artwork, round, source, menu, ...rest }: CardProps) {
  const key = routeKey(route);
  const isCurrent = usePlayer((s) => s.context?.key === key && s.track !== null);
  const playing = usePlayer((s) => isCurrent && s.playing);
  const drop = useDropTarget(`card:${key}`, {
    accepts: rest.accepts ?? (() => []),
    drop: rest.onDrop ?? (() => {}),
  });
  return (
    <div
      className="card"
      data-round={round || undefined}
      data-current={isCurrent || undefined}
      onContextMenu={(event) => {
        event.preventDefault();
        openMenu(event, menu());
      }}
      onPointerDown={(event) => {
        // The title is a button that covers the card, so drags may start on it.
        if (rest.drag) startDrag(event, rest.drag, ".play-button");
      }}
      {...drop}
    >
      <div className="card-art">
        {artwork}
        {source && (
          <div className="card-play" data-visible={playing || undefined}>
            <PlayButton
              playing={playing}
              size={44}
              label={`Play ${title}`}
              onClick={() => (isCurrent ? player.toggle() : void playSource(source, key, title))}
            />
          </div>
        )}
      </div>
      {/* The link covers the whole card, below the play button. */}
      <button type="button" className="card-title" onClick={() => navigate(route)} title={title}>
        {title}
      </button>
      <div className="card-subtitle">{subtitle}</div>
    </div>
  );
}

export function AlbumCard({ album, showArtist = true }: { album: Album; showArtist?: boolean }) {
  return (
    <Card
      route={{ page: "album", id: album.id }}
      title={album.title}
      subtitle={
        showArtist ? album.artist : [album.year, count(album.trackCount, "song")].filter(Boolean).join(" · ")
      }
      artwork={<Artwork id={album.artwork} name={album.title} kind="album" size="large" />}
      source={{ type: "album", id: album.id }}
      menu={() => albumMenu(album)}
    />
  );
}

/** `plays` adds how often the user listened to them. */
export function ArtistCard({ artist, plays = false }: { artist: Artist; plays?: boolean }) {
  const route = { page: "artist", id: artist.id } as const;
  const source = { type: "artist", id: artist.id } as const;
  return (
    <Card
      route={route}
      title={artist.name}
      subtitle={[count(artist.trackCount, "song"), plays && count(artist.plays, "play")]
        .filter(Boolean)
        .join(" · ")}
      artwork={<Artwork id={artist.artwork} name={artist.name} kind="artist" size="large" round />}
      round
      source={source}
      menu={() => collectionMenu(source, routeKey(route), artist.name)}
    />
  );
}

export function GenreCard({ genre }: { genre: Genre }) {
  const route = { page: "genre", name: genre.name } as const;
  const source = { type: "genre", name: genre.name } as const;
  return (
    <Card
      route={route}
      title={genre.name}
      subtitle={count(genre.trackCount, "song")}
      artwork={<Artwork id={genre.artwork} name={genre.name} kind="genre" size="large" />}
      source={source}
      menu={() => collectionMenu(source, routeKey(route), genre.name)}
    />
  );
}

export function PlaylistCard({ playlist }: { playlist: Playlist }) {
  return (
    <Card
      route={{ page: "playlist", id: playlist.id }}
      title={playlist.name}
      subtitle={count(playlist.trackCount, "song")}
      artwork={<PlaylistArtwork playlist={playlist} size="large" />}
      source={playlist.trackCount ? { type: "playlist", id: playlist.id } : undefined}
      menu={() => playlistMenu(playlist)}
      drag={() => ({ type: "playlist", id: playlist.id, label: playlist.name })}
      accepts={(payload) => (payload.type === "tracks" ? ["inside"] : [])}
      onDrop={(payload) => {
        if (payload.type === "tracks") void addToPlaylist(playlist, payload.ids);
      }}
    />
  );
}

export function FolderCard({ folder }: { folder: Folder }) {
  const playlists = useLibrary((s) => s.playlists.filter((p) => p.folderId === folder.id).length);
  const folders = useLibrary((s) => s.folders.filter((f) => f.parentId === folder.id).length);
  const contents = [
    playlists > 0 && count(playlists, "playlist"),
    folders > 0 && count(folders, "folder"),
  ].filter(Boolean);
  return (
    <Card
      route={{ page: "folder", id: folder.id }}
      title={folder.name}
      subtitle={contents.join(" · ") || "Empty"}
      artwork={<Artwork id={null} name={folder.name} kind="folder" size="large" />}
      menu={() => folderMenu(folder)}
      drag={() => ({ type: "folder", id: folder.id, label: folder.name })}
      accepts={(payload) =>
        payload.type === "playlist" || (payload.type === "folder" && payload.id !== folder.id)
          ? ["inside"]
          : []
      }
      onDrop={(payload) => {
        if (payload.type === "playlist" || payload.type === "folder") {
          void attempt(api.moveItem(payload.type, payload.id, folder.id, null));
        }
      }}
    />
  );
}

/** The folder that Audify keeps by itself: all music files on this PC. */
export function InstalledCard() {
  const { data } = useQuery("installed", () => api.trackIds({ type: "installed" }), ["tracks"]);
  const source: TrackSource = { type: "installed" };
  return (
    <Card
      route={{ page: "installed" }}
      title="Installed"
      subtitle={data ? count(data.ids.length, "song") : "Music files on this PC"}
      artwork={<Artwork id={null} name="Installed" kind="folder" size="large" />}
      source={data?.ids.length ? source : undefined}
      menu={() => collectionMenu(source, "installed", "Installed")}
    />
  );
}

const CARD_MIN = 168;
const GAP = 8;

/** A grid that only renders the visible rows, for libraries of any size. */
export function CardGrid<T>({
  items,
  keyOf,
  render,
  scroller,
}: {
  items: T[];
  keyOf: (item: T) => string | number;
  render: (item: T) => ReactNode;
  scroller: React.RefObject<HTMLElement | null>;
}) {
  const grid = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [margin, setMargin] = useState(0);

  useLayoutEffect(() => {
    const element = grid.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setWidth(element.clientWidth));
    observer.observe(element);
    setWidth(element.clientWidth);
    return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    if (!grid.current || !scroller.current) return;
    const top =
      grid.current.getBoundingClientRect().top - scroller.current.getBoundingClientRect().top;
    setMargin(top + scroller.current.scrollTop);
  });

  const columns = Math.max(2, Math.floor((width + GAP) / (CARD_MIN + GAP)));
  const cardWidth = (width - GAP * (columns - 1)) / columns;
  const rowHeight = Math.round(cardWidth + 50 + GAP);
  const virtualizer = useVirtualizer({
    count: width ? Math.ceil(items.length / columns) : 0,
    getScrollElement: () => scroller.current,
    estimateSize: () => rowHeight,
    overscan: 2,
    scrollMargin: margin,
  });
  useEffect(() => virtualizer.measure(), [rowHeight, virtualizer]);

  return (
    <div ref={grid} className="card-grid" style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
      {virtualizer.getVirtualItems().map((row) => (
        <div
          key={row.index}
          className="card-row"
          style={{
            transform: `translateY(${row.start - margin}px)`,
            gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
          }}
        >
          {items.slice(row.index * columns, (row.index + 1) * columns).map((item) => (
            <div key={keyOf(item)} style={{ minWidth: 0 }}>
              {render(item)}
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

/** One horizontal row of cards that scrolls sideways. */
export function Shelf({
  title,
  onMore,
  children,
}: {
  title: string;
  onMore?: () => void;
  children: ReactNode;
}) {
  const row = useRef<HTMLDivElement>(null);
  const [more, setMore] = useState({ left: false, right: false });
  const measure = () => {
    const { scrollLeft, scrollWidth, clientWidth } = row.current!;
    const left = scrollLeft > 4;
    const right = scrollLeft + clientWidth < scrollWidth - 4;
    setMore((m) => (m.left === left && m.right === right ? m : { left, right }));
  };
  useEffect(() => {
    const observer = new ResizeObserver(measure);
    observer.observe(row.current!);
    return () => observer.disconnect();
  }, []);
  useEffect(measure, [children]);
  const scroll = (direction: number) => {
    const element = row.current!;
    const smooth = document.documentElement.dataset.motion !== "off";
    element.scrollBy({
      left: direction * element.clientWidth * 0.8,
      behavior: smooth ? "smooth" : "instant",
    });
  };
  return (
    <section className="shelf">
      <header className="shelf-head">
        <h2>{title}</h2>
        {onMore && (
          <button type="button" className="quiet-button" onClick={onMore}>
            Show all
          </button>
        )}
        {(more.left || more.right) && (
          <span className="shelf-arrows">
            <IconButton
              icon={ChevronLeft}
              label="Scroll back"
              disabled={!more.left}
              onClick={() => scroll(-1)}
            />
            <IconButton
              icon={ChevronRight}
              label="Scroll on"
              disabled={!more.right}
              onClick={() => scroll(1)}
            />
          </span>
        )}
      </header>
      <div ref={row} className="shelf-row" onScroll={measure}>
        {children}
      </div>
    </section>
  );
}
