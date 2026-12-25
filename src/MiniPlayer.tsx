import { Maximize2, Pause, Play, SkipBack, SkipForward, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { Artwork } from "./components/Artwork";
import { IconButton, LikeButton } from "./components/controls";
import { SeekBar } from "./components/SeekBar";
import { api } from "./lib/api";
import { player, usePlayer } from "./state/player";
import { useSetting } from "./state/settings";

export function MiniPlayer() {
  const { track, playing, hasNext } = usePlayer();
  const tinted = useSetting("artworkColors");
  return (
    <div
      className="mini"
      data-tauri-drag-region
      style={{ "--tint": (tinted && track?.color) || "transparent" } as React.CSSProperties}
      onWheel={(event) => player.changeVolume(event.deltaY < 0 ? 0.05 : -0.05)}
    >
      <Artwork
        id={track?.artwork}
        name={track?.album ?? track?.title ?? "Audify"}
        kind="song"
        size="large"
      />
      <div className="mini-main" data-tauri-drag-region>
        <div className="mini-head" data-tauri-drag-region>
          <div className="now-text" data-tauri-drag-region>
            <span className="now-title" data-tauri-drag-region>
              {track?.title ?? "Nothing playing"}
            </span>
            <span className="mini-artist" data-tauri-drag-region>
              {track?.artist ?? "Audify"}
            </span>
          </div>
          <IconButton
            icon={Maximize2}
            size={14}
            label="Back to the full player"
            onClick={() => void api.closeMini()}
          />
          <IconButton
            icon={X}
            size={15}
            label="Close mini player"
            onClick={() => void getCurrentWindow().close()}
          />
        </div>
        <div className="mini-controls" data-tauri-drag-region>
          <IconButton icon={SkipBack} filled label="Previous" disabled={!track} onClick={player.previous} />
          <button
            type="button"
            className="transport-play"
            style={{ width: 34, height: 34 }}
            aria-label={playing ? "Pause" : "Play"}
            disabled={!track}
            onClick={player.toggle}
          >
            {playing ? (
              <Pause size={16} fill="currentColor" strokeWidth={1.2} />
            ) : (
              <Play size={16} fill="currentColor" strokeWidth={1.2} data-play />
            )}
          </button>
          <IconButton icon={SkipForward} filled label="Next" disabled={!hasNext} onClick={player.next} />
          <span className="spacer" data-tauri-drag-region />
          {track && <LikeButton id={track.id} liked={track.liked} size={16} />}
        </div>
        <SeekBar slim />
      </div>
    </div>
  );
}
