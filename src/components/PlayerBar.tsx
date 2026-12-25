import {
  ListMusic,
  Pause,
  PictureInPicture2,
  Play,
  Plus,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume1,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useRef } from "react";

import { api } from "../lib/api";
import { comboLabel } from "../lib/shortcuts";
import { navigate } from "../state/nav";
import { player, usePlayer } from "../state/player";
import { useSetting } from "../state/settings";
import { attempt, openMenu, openMenuAbove, toastError, toggleQueue, useUi } from "../state/ui";
import { ArtistLinks } from "./ArtistLinks";
import { Artwork } from "./Artwork";
import { IconButton, LikeButton } from "./controls";
import { playlistChoices, songMenu } from "./menus";
import { SeekBar } from "./SeekBar";

function useHint(label: string, action: string): string {
  const combo = useSetting("shortcuts")[action]?.app;
  return combo ? `${label} (${comboLabel(combo)})` : label;
}

export function TransportControls({ large = 38 }: { large?: number }) {
  const { playing, shuffle, repeat, hasNext, track } = usePlayer();
  const repeatLabel = { off: "Repeat all", all: "Repeat one song", one: "Turn repeat off" }[repeat];
  return (
    <div className="transport">
      <LikeButton id={track?.id ?? 0} liked={track?.liked ?? false} disabled={!track} />
      <IconButton
        icon={Shuffle}
        size={17}
        active={shuffle}
        label={useHint(shuffle ? "Turn shuffle off" : "Shuffle", "shuffle")}
        onClick={player.toggleShuffle}
      />
      <IconButton
        icon={SkipBack}
        size={19}
        filled
        label={useHint("Previous", "previous")}
        disabled={!track}
        onClick={player.previous}
      />
      <button
        type="button"
        className="transport-play"
        style={{ width: large, height: large }}
        aria-label={playing ? "Pause" : "Play"}
        title={useHint(playing ? "Pause" : "Play", "playPause")}
        disabled={!track}
        onClick={player.toggle}
      >
        {playing ? (
          <Pause size={large * 0.47} fill="currentColor" strokeWidth={1.2} />
        ) : (
          <Play size={large * 0.47} fill="currentColor" strokeWidth={1.2} data-play />
        )}
      </button>
      <IconButton
        icon={SkipForward}
        size={19}
        filled
        label={useHint("Next", "next")}
        disabled={!hasNext}
        onClick={player.next}
      />
      <IconButton
        icon={repeat === "one" ? Repeat1 : Repeat}
        size={17}
        active={repeat !== "off"}
        label={useHint(repeatLabel, "repeat")}
        onClick={player.cycleRepeat}
      />
      <IconButton
        icon={Plus}
        size={20}
        label="Add to a playlist"
        aria-haspopup="menu"
        disabled={!track}
        onClick={(event) => {
          const id = track!.id;
          openMenuAbove(event.currentTarget, playlistChoices(() => Promise.resolve([id])));
        }}
      />
    </div>
  );
}

export function Volume() {
  const volume = usePlayer((s) => (s.muted ? 0 : s.volume));
  const muted = usePlayer((s) => s.muted);
  const fixed = usePlayer((s) => s.online?.service === "spotify");
  const bar = useRef<HTMLDivElement>(null);
  const Icon = volume === 0 ? VolumeX : volume < 0.5 ? Volume1 : Volume2;

  const set = (event: React.PointerEvent) => {
    const box = bar.current!.getBoundingClientRect();
    player.setVolume(Math.max(0, Math.min(1, (event.clientX - box.left) / box.width)));
  };
  return (
    <div
      className="volume"
      data-fixed={fixed || undefined}
      onWheel={(event) => player.changeVolume(event.deltaY < 0 ? 0.05 : -0.05)}
    >
      <IconButton
        icon={Icon}
        label={useHint(muted ? "Unmute" : "Mute", "mute")}
        onClick={player.toggleMute}
      />
      <div
        ref={bar}
        className="volume-bar"
        role="slider"
        tabIndex={0}
        aria-label="Volume"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(volume * 100)}
        title={
          fixed
            ? "Spotify’s player always uses the volume of Windows"
            : `${Math.round(volume * 100)}%`
        }
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          set(event);
        }}
        onPointerMove={(event) => {
          if (event.currentTarget.hasPointerCapture(event.pointerId)) set(event);
        }}
        onKeyDown={(event) => {
          if (event.ctrlKey) return;
          const up = event.key === "ArrowRight" || event.key === "ArrowUp";
          const down = event.key === "ArrowLeft" || event.key === "ArrowDown";
          if (up || down) {
            event.preventDefault();
            player.changeVolume(up ? 0.05 : -0.05);
          }
        }}
      >
        <div className="seek-line">
          <div className="seek-fill" style={{ transform: `scaleX(${volume})` }} />
          <div className="seek-knob" style={{ left: `${volume * 100}%` }} />
        </div>
      </div>
    </div>
  );
}

export function PlayerBar() {
  const track = usePlayer((s) => s.track);
  const compact = useSetting("compactPlayer");
  const queueOpen = useUi((s) => s.queueOpen);

  return (
    <footer className="player" data-compact={compact || undefined} aria-label="Player">
      <div
        className="now-playing"
        onContextMenu={(event) => {
          if (!track) return;
          event.preventDefault();
          const at = { clientX: event.clientX, clientY: event.clientY };
          songMenu([track.id]).then((items) => openMenu(at, items), toastError);
        }}
      >
        {track ? (
          <>
            <button
              type="button"
              className="now-art"
              aria-label="Go to album"
              disabled={track.albumId === null}
              onClick={() => navigate({ page: "album", id: track.albumId! })}
            >
              <Artwork id={track.artwork} name={track.album ?? track.title} kind="song" />
            </button>
            <div className="now-text">
              <span className="now-title" title={track.title}>
                {track.title}
              </span>
              <ArtistLinks artists={track.artists} name={track.artist} />
            </div>
          </>
        ) : (
          <span className="now-empty">Pick a song to start listening</span>
        )}
      </div>

      <div className="player-centre">
        <TransportControls large={compact ? 34 : 38} />
        <SeekBar slim={compact} />
      </div>

      <div className="player-end">
        <IconButton
          icon={ListMusic}
          active={queueOpen}
          label={useHint("Queue", "queue")}
          onClick={toggleQueue}
        />
        <IconButton
          icon={PictureInPicture2}
          label={useHint("Mini player", "miniPlayer")}
          onClick={() => void attempt(api.openMini())}
        />
        <Volume />
      </div>
    </footer>
  );
}
