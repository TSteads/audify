import { useVirtualizer } from "@tanstack/react-virtual";
import { CircleAlert, Clock3, Ellipsis, GripVertical } from "lucide-react";
import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import { api } from "../lib/api";
import { relativeDate, time } from "../lib/format";
import type { PlayContext, Sort, SortKey } from "../lib/types";
import { type DropPlace, startDrag, useDropTarget } from "../state/drag";
import { SERVICES } from "../state/imports";
import { trackCache, useTrack } from "../state/library";
import { navigate } from "../state/nav";
import { player, usePlayer } from "../state/player";
import { useSetting } from "../state/settings";
import { attempt, openMenu, toastError, useUi } from "../state/ui";
import { ArtistLinks } from "./ArtistLinks";
import { Artwork } from "./Artwork";
import { CoverPlay, Equaliser, LikeButton } from "./controls";
import { songMenu } from "./menus";

export type Column = "album" | "added" | "played" | "plays";

interface Props {
  ids: number[];
  /** Playlist entry ids, parallel to `ids`. */
  entries?: number[] | null;
  context: PlayContext;
  columns?: Column[];
  /** Album pages show track numbers and leave out the artwork. */
  numbered?: boolean;
  sort?: Sort | null;
  onSort?: (sort: Sort | null) => void;
  /** Set for playlists in their own order, which can be rearranged. */
  playlist?: { id: number; reorder: boolean };
  scroller: React.RefObject<HTMLElement | null>;
}

const HEADINGS: Record<Column, { label: string; key?: SortKey }> = {
  album: { label: "Album", key: "album" },
  added: { label: "Date added", key: "addedAt" },
  played: { label: "Last played" },
  plays: { label: "Plays", key: "playCount" },
};

export function TrackList(props: Props) {
  const { ids, entries, context, columns = ["album", "added"], scroller, playlist } = props;
  const { numbered = false, sort, onSort } = props;
  const rowHeight = useSetting("density") === "compact" ? 44 : 56;
  const list = useRef<HTMLDivElement>(null);
  const [margin, setMargin] = useState(0);
  // Rows are identified by position-independent keys, so the selection
  // survives sorting and rearranging.
  const keys = entries ?? ids;
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const anchor = useRef<number | null>(null);

  useLayoutEffect(() => {
    if (!list.current || !scroller.current) return;
    const top =
      list.current.getBoundingClientRect().top - scroller.current.getBoundingClientRect().top;
    setMargin(top + scroller.current.scrollTop);
  });

  // Forget selected songs that are gone.
  useEffect(() => {
    setSelected((current) => {
      if (current.size === 0) return current;
      const present = new Set(keys);
      const kept = [...current].filter((key) => present.has(key));
      return kept.length === current.size ? current : new Set(kept);
    });
  }, [keys]);

  const virtualizer = useVirtualizer({
    count: ids.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => rowHeight,
    overscan: 8,
    scrollMargin: margin,
  });
  useEffect(() => virtualizer.measure(), [rowHeight, virtualizer]);

  // The latest values for handlers that must not change between renders.
  const latest = useRef({ ids, keys, entries, selected, context, playlist });
  latest.current = { ids, keys, entries, selected, context, playlist };

  const selectionFor = useCallback((index: number) => {
    const { ids, keys, selected } = latest.current;
    if (!selected.has(keys[index])) return { ids: [ids[index]], keys: [keys[index]] };
    const indexes = keys.map((_, i) => i).filter((i) => selected.has(keys[i]));
    return { ids: indexes.map((i) => ids[i]), keys: indexes.map((i) => keys[i]) };
  }, []);

  const handlers = useMemo<RowHandlers>(
    () => ({
      select: (index, event) => {
        const { keys, selected } = latest.current;
        const key = keys[index];
        if (event.shiftKey && anchor.current !== null) {
          const from = Math.min(anchor.current, index);
          const to = Math.max(anchor.current, index);
          setSelected(new Set(keys.slice(from, to + 1)));
          return;
        }
        anchor.current = index;
        if (event.ctrlKey) {
          const next = new Set(selected);
          if (!next.delete(key)) next.add(key);
          setSelected(next);
        } else {
          setSelected(new Set([key]));
        }
      },
      play: (index) => player.play(latest.current.ids, index, latest.current.context),
      menu: (index, event) => {
        event.preventDefault();
        const { keys, entries, selected, playlist } = latest.current;
        if (!selected.has(keys[index])) {
          setSelected(new Set([keys[index]]));
          anchor.current = index;
        }
        const chosen = selectionFor(index);
        const at = { clientX: event.clientX, clientY: event.clientY };
        songMenu(chosen.ids, {
          playlist: playlist && entries ? { id: playlist.id, entries: chosen.keys } : undefined,
        }).then((items) => openMenu(at, items), toastError);
      },
      drag: (index, event) =>
        startDrag(event, () => {
          const { entries, playlist } = latest.current;
          const chosen = selectionFor(index);
          const label =
            chosen.ids.length === 1
              ? (trackCache.peek(chosen.ids[0])?.title ?? "1 song")
              : `${chosen.ids.length} songs`;
          return {
            type: "tracks",
            ids: chosen.ids,
            label,
            from: playlist && entries ? { playlist: playlist.id, entries: chosen.keys } : undefined,
          };
        }),
      drop: (index, place, moved) => {
        const { keys, playlist } = latest.current;
        if (!playlist) return;
        const before = place === "before" ? keys[index] : (keys[index + 1] ?? null);
        void attempt(api.moveInPlaylist(playlist.id, moved, before));
      },
    }),
    [selectionFor],
  );

  // Keyboard control for the selection.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      const { dialog, menu } = useUi.getState();
      if (dialog || menu || target.closest("input, textarea, select")) return;
      const { ids, keys, entries, selected, playlist } = latest.current;
      const current = anchor.current;
      if (event.ctrlKey && event.code === "KeyA") {
        event.preventDefault();
        setSelected(new Set(keys));
      } else if (event.key === "Escape") {
        setSelected(new Set());
      } else if (event.key === "Enter" && selected.size && !target.closest("button")) {
        const index = keys.findIndex((key) => selected.has(key));
        if (index >= 0) player.play(ids, index, latest.current.context);
      } else if (event.key === "Delete" && selected.size && playlist && entries) {
        void attempt(api.removeFromPlaylist(playlist.id, [...selected]));
      } else if (
        (event.key === "ArrowDown" || event.key === "ArrowUp") &&
        !event.ctrlKey &&
        !event.altKey &&
        selected.size &&
        current !== null
      ) {
        event.preventDefault();
        const step = event.key === "ArrowDown" ? 1 : -1;
        const index = Math.max(0, Math.min(keys.length - 1, current + step));
        anchor.current = index;
        setSelected(new Set([keys[index]]));
        virtualizer.scrollToIndex(index);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [virtualizer]);

  const heading = (label: string, key?: SortKey, className = "") => {
    if (!onSort || !key) return <span className={className}>{label}</span>;
    const active = sort?.key === key;
    return (
      <button
        type="button"
        className={`${className} sortable`}
        aria-label={`Sort by ${label.toLowerCase()}`}
        data-sort={active ? (sort.desc ? "desc" : "asc") : undefined}
        // Ascending, then descending, then back to the natural order.
        onClick={() =>
          onSort(!active ? { key, desc: false } : sort.desc ? null : { key, desc: true })
        }
      >
        {label}
      </button>
    );
  };

  const reorder = playlist?.reorder ?? false;
  return (
    <div
      className="track-list"
      data-numbered={numbered || undefined}
      style={{ "--columns": columns.map((c) => (c === "album" ? "minmax(0, 4fr)" : "minmax(86px, 1.6fr)")).join(" ") } as React.CSSProperties}
      role="grid"
      aria-rowcount={ids.length}
      aria-multiselectable
    >
      <div className="track-row track-head" role="row">
        <span className="track-index" role="columnheader">#</span>
        <span className="head-title" role="columnheader">
          {heading("Title", "title")}
          {!numbered && heading("Artist", "artist")}
        </span>
        {columns.map((column) => (
          <span key={column} className={`cell cell-${column}`} role="columnheader">
            {heading(HEADINGS[column].label, HEADINGS[column].key)}
          </span>
        ))}
        <span className="track-end" role="columnheader">
          <Clock3 size={15} aria-label="Duration" />
        </span>
      </div>
      <div ref={list} role="rowgroup" style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
        {virtualizer.getVirtualItems().map((item) => (
          <Row
            key={keys[item.index]}
            id={ids[item.index]}
            rowKey={keys[item.index]}
            index={item.index}
            top={item.start - margin}
            height={rowHeight}
            columns={columns}
            numbered={numbered}
            reorder={reorder}
            playlist={playlist?.id}
            context={context.key}
            selected={selected.has(keys[item.index])}
            handlers={handlers}
          />
        ))}
      </div>
    </div>
  );
}

interface RowHandlers {
  select: (index: number, event: React.MouseEvent) => void;
  play: (index: number) => void;
  menu: (index: number, event: React.MouseEvent) => void;
  drag: (index: number, event: React.PointerEvent) => void;
  drop: (index: number, place: DropPlace, entries: number[]) => void;
}

interface RowProps {
  id: number;
  rowKey: number;
  index: number;
  top: number;
  height: number;
  columns: Column[];
  numbered: boolean;
  reorder: boolean;
  playlist?: number;
  context: string;
  selected: boolean;
  handlers: RowHandlers;
}

const Row = memo(function Row(props: RowProps) {
  const { id, rowKey, index, top, height, columns, numbered, reorder, playlist, context } = props;
  const { selected, handlers } = props;
  const track = useTrack(id);
  const current = usePlayer((s) => s.track?.id === id && (!s.context || s.context.key === context));
  const playing = usePlayer((s) => current && s.playing);

  const drop = useDropTarget(`row:${context}:${rowKey}`, {
    accepts: (payload) =>
      reorder && payload.type === "tracks" && payload.from?.playlist === playlist
        ? ["before", "after"]
        : [],
    drop: (payload, place) => {
      if (payload.type === "tracks" && payload.from) handlers.drop(index, place, payload.from.entries);
    },
  });

  const style = { height, transform: `translateY(${top}px)` };
  if (!track) return <div className="track-row track-pending" style={style} />;

  const play = () => (current ? player.toggle() : handlers.play(index));
  const link = (go: () => void) => (event: React.MouseEvent) => {
    event.stopPropagation();
    go();
  };

  return (
    <div
      className="track-row"
      role="row"
      aria-rowindex={index + 1}
      aria-selected={selected}
      data-current={current || undefined}
      data-missing={track.missing || undefined}
      style={style}
      onClick={(event) => handlers.select(index, event)}
      onDoubleClick={(event) => {
        if (!(event.target as Element).closest("button")) handlers.play(index);
      }}
      onContextMenu={(event) => handlers.menu(index, event)}
      onPointerDown={(event) => handlers.drag(index, event)}
      {...drop}
    >
      <span className="track-index" role="gridcell">
        <span className="track-number">
          {current ? (
            <Equaliser playing={playing} />
          ) : numbered ? (
            (track.trackNo ?? index + 1)
          ) : (
            index + 1
          )}
        </span>
        {/* Albums show one cover for all, so the button sits on the number. */}
        {numbered && <CoverPlay playing={playing} title={track.title} onClick={play} />}
      </span>

      <span className="track-main" role="gridcell">
        {!numbered && (
          <span className="cover">
            <Artwork id={track.artwork} name={track.album ?? track.title} kind="song" />
            <CoverPlay playing={playing} title={track.title} onClick={play} />
          </span>
        )}
        <span className="track-text">
          <span className="track-title">
            {track.title}
            {track.missing && (
              <span className="missing-badge" title="The file could not be found">
                <CircleAlert size={13} /> Missing
              </span>
            )}
            {track.service && (
              <span className="service-badge" title={`Plays from ${SERVICES[track.service]}`}>
                {SERVICES[track.service]}
              </span>
            )}
          </span>
          <ArtistLinks artists={track.artists} name={track.artist} className="track-artist" />
        </span>
      </span>

      {columns.map((column) => (
        <span key={column} className={`cell cell-${column}`} role="gridcell">
          {column === "album" &&
            (track.albumId !== null ? (
              <button
                type="button"
                className="text-link"
                onClick={link(() => navigate({ page: "album", id: track.albumId! }))}
              >
                {track.album}
              </button>
            ) : (
              <span className="faint">–</span>
            ))}
          {column === "added" && relativeDate(track.addedAt)}
          {column === "played" && track.lastPlayedAt !== null && relativeDate(track.lastPlayedAt)}
          {column === "plays" && (track.playCount || <span className="faint">–</span>)}
        </span>
      ))}

      <span className="track-end" role="gridcell">
        <LikeButton id={track.id} liked={track.liked} size={16} />
        <span className="track-time">{track.duration > 0 && time(track.duration)}</span>
        <button
          type="button"
          className="icon-button row-more"
          aria-label={`More options for ${track.title}`}
          onClick={(event) => {
            event.stopPropagation();
            handlers.menu(index, event);
          }}
        >
          <Ellipsis size={17} />
        </button>
      </span>
      {reorder && <GripVertical className="row-grip" size={14} aria-hidden />}
    </div>
  );
});
