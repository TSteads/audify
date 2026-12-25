import { useVirtualizer } from "@tanstack/react-virtual";
import { ListMusic, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { api } from "../lib/api";
import { count } from "../lib/format";
import type { QueueItem, QueueView } from "../lib/types";
import { startDrag, useDropTarget } from "../state/drag";
import { trackCache, useTrack } from "../state/library";
import { player, usePlayer } from "../state/player";
import { attempt, openMenu, toastError, toggleQueue } from "../state/ui";
import { Artwork } from "./Artwork";
import { EmptyState, Equaliser, IconButton } from "./controls";
import { newPlaylist, songMenu } from "./menus";
import { panelHandle, usePanelDrop } from "./Panels";

type Line =
  | { type: "heading"; text: string }
  | { type: "song"; item: QueueItem; next: number | null };

export function QueuePanel() {
  const version = usePlayer((s) => s.queueVersion);
  const uid = usePlayer((s) => s.uid);
  const context = usePlayer((s) => s.context);
  const [queue, setQueue] = useState<QueueView>({ items: [], index: 0 });
  const scroller = useRef<HTMLDivElement>(null);
  const panelDrop = usePanelDrop("queue");

  useEffect(() => {
    let active = true;
    api.queue().then((view) => active && setQueue(view), toastError);
    return () => {
      active = false;
    };
  }, [version, uid]);

  // The current song, songs queued by hand, then the rest of the album or playlist.
  const lines: Line[] = [];
  const { items, index } = queue;
  if (items[index]) {
    lines.push({ type: "heading", text: "Now playing" });
    lines.push({ type: "song", item: items[index], next: items[index + 1]?.uid ?? null });
    items.slice(index + 1).forEach((item, i, upcoming) => {
      const previous = upcoming[i - 1];
      if (!previous || previous.manual !== item.manual) {
        const rest = context ? `Next from ${context.label}` : "Next up";
        lines.push({ type: "heading", text: item.manual ? "Next in your queue" : rest });
      }
      lines.push({ type: "song", item, next: upcoming[i + 1]?.uid ?? null });
    });
  }
  const upcoming = Math.max(0, items.length - index - 1);

  const virtualizer = useVirtualizer({
    count: lines.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => (lines[i].type === "heading" ? 40 : 54),
    getItemKey: (i) => {
      const line = lines[i];
      return line.type === "song" ? line.item.uid : `heading-${i}`;
    },
    overscan: 6,
  });
  useEffect(() => virtualizer.measure(), [queue, virtualizer]);

  return (
    <aside className="queue panel" aria-label="Queue" {...panelDrop}>
      <header className="queue-head" {...panelHandle("queue")}>
        <h2>Queue</h2>
        {upcoming > 0 && (
          <>
            <button
              type="button"
              className="quiet-button"
              onClick={() => newPlaylist(null, items.slice(index).map((i) => i.trackId))}
            >
              Save
            </button>
            <button type="button" className="quiet-button" onClick={() => void attempt(api.queueClear())}>
              Clear
            </button>
          </>
        )}
        <IconButton icon={X} label="Close queue" onClick={toggleQueue} />
      </header>
      {lines.length === 0 ? (
        <EmptyState icon={ListMusic} title="Nothing queued">
          Play something, or add songs from their right-click menu.
        </EmptyState>
      ) : (
        <div className="queue-scroll" ref={scroller} data-scroller>
          <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
            {virtualizer.getVirtualItems().map((row) => {
              const line = lines[row.index];
              const style = { height: row.size, transform: `translateY(${row.start}px)` };
              return line.type === "heading" ? (
                <h3 key={row.key} className="queue-line queue-heading" style={style}>
                  {line.text}
                </h3>
              ) : (
                <QueueRow
                  key={row.key}
                  item={line.item}
                  next={line.next}
                  current={line.item.uid === items[index].uid}
                  style={style}
                />
              );
            })}
          </div>
        </div>
      )}
      {upcoming > 0 && <footer className="queue-foot">{count(upcoming, "song")} up next</footer>}
    </aside>
  );
}

function QueueRow({
  item,
  next,
  current,
  style,
}: {
  item: QueueItem;
  next: number | null;
  current: boolean;
  style: React.CSSProperties;
}) {
  const track = useTrack(item.trackId);
  const playing = usePlayer((s) => current && s.playing);
  const drop = useDropTarget(`queue:${item.uid}`, {
    accepts: (payload) => {
      if (payload.type !== "queue" || payload.uid === item.uid) return [];
      return current ? ["after"] : ["before", "after"];
    },
    drop: (payload, place) => {
      if (payload.type === "queue") {
        void attempt(api.queueMove(payload.uid, place === "before" ? item.uid : next));
      }
    },
  });
  if (!track) return <div className="queue-line" style={style} />;
  return (
    <div
      className="queue-line queue-song"
      style={style}
      data-current={current || undefined}
      data-missing={track.missing || undefined}
      onDoubleClick={() => (current ? player.toggle() : void attempt(api.queueJump(item.uid)))}
      onPointerDown={(event) => {
        if (current) return;
        startDrag(event, () => ({
          type: "queue",
          uid: item.uid,
          trackId: item.trackId,
          label: trackCache.peek(item.trackId)?.title ?? "Song",
        }));
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        const at = { clientX: event.clientX, clientY: event.clientY };
        songMenu([item.trackId]).then((items) => {
          const extra = {
            label: "Remove from queue",
            icon: <X size={16} />,
            run: () => void attempt(api.queueRemove([item.uid])),
          };
          openMenu(at, [extra, { type: "separator" }, ...items]);
        }, toastError);
      }}
      {...drop}
    >
      <Artwork id={track.artwork} name={track.album ?? track.title} kind="song" />
      <span className="track-text">
        <span className="track-title">{track.title}</span>
        <span className="track-artist">{track.artist}</span>
      </span>
      {current ? (
        <Equaliser playing={playing} />
      ) : (
        <IconButton
          icon={X}
          size={15}
          label={`Remove ${track.title} from the queue`}
          onClick={() => void attempt(api.queueRemove([item.uid]))}
        />
      )}
    </div>
  );
}
