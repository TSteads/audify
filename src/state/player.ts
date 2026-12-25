import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { create } from "zustand";

import { api } from "../lib/api";
import type { PlayContext, PlayerState, Repeat } from "../lib/types";
import { toast, toastError } from "./ui";

interface PlayerStore extends PlayerState {
  /** When `position` was correct, on the `performance.now()` clock. */
  receivedAt: number;
}

export const usePlayer = create<PlayerStore>(() => ({
  playing: false,
  track: null,
  uid: null,
  position: 0,
  duration: 0,
  volume: 0.7,
  muted: false,
  shuffle: false,
  repeat: "off",
  context: null,
  hasNext: false,
  queueLength: 0,
  queueVersion: 0,
  online: null,
  receivedAt: 0,
}));

function receive(state: PlayerState): void {
  usePlayer.setState({ ...state, receivedAt: performance.now() });
}

export async function startPlayer(): Promise<void> {
  await listen<PlayerState>("player", ({ payload }) => receive(payload));
  receive(await api.playerState());

  // The position is extrapolated between updates; this keeps it honest.
  const resync = () => {
    if (!document.hidden) api.playerState().then(receive, console.error);
  };
  setInterval(() => usePlayer.getState().playing && resync(), 5000);
  document.addEventListener("visibilitychange", resync);
}

export function livePosition(): number {
  const { playing, position, duration, receivedAt, online } = usePlayer.getState();
  const moving = playing && (online?.running ?? true);
  const elapsed = moving ? (performance.now() - receivedAt) / 1000 : 0;
  return Math.min(position + elapsed, duration || Infinity);
}

/** The playback position, refreshed while playing and visible. */
export function usePosition(interval = 250): number {
  const playing = usePlayer((s) => s.playing);
  const receivedAt = usePlayer((s) => s.receivedAt);
  const [position, setPosition] = useState(livePosition);
  useEffect(() => {
    setPosition(livePosition());
    if (!playing) return;
    const timer = setInterval(() => !document.hidden && setPosition(livePosition()), interval);
    return () => clearInterval(timer);
  }, [playing, receivedAt, interval]);
  return position;
}

const run = (action: Promise<unknown>) => void action.catch(toastError);

export const player = {
  toggle: () => run(api.togglePlay()),
  next: () => run(api.next()),
  previous: () => run(api.previous()),
  seek: (seconds: number) => {
    usePlayer.setState({ position: seconds, receivedAt: performance.now() });
    run(api.seek(seconds));
  },
  seekBy: (seconds: number) => {
    const { track, duration } = usePlayer.getState();
    if (!track) return;
    const end = duration ? duration - 1 : Infinity;
    player.seek(Math.max(0, Math.min(end, livePosition() + seconds)));
  },
  setVolume: (volume: number) => {
    usePlayer.setState({ volume, muted: false });
    run(api.setVolume(volume));
  },
  changeVolume: (delta: number) => run(api.changeVolume(delta)),
  toggleMute: () => run(api.toggleMute()),
  toggleShuffle: () => run(api.setShuffle(!usePlayer.getState().shuffle)),
  cycleRepeat: () => {
    const order: Repeat[] = ["off", "all", "one"];
    const next = order[(order.indexOf(usePlayer.getState().repeat) + 1) % order.length];
    run(api.setRepeat(next));
  },
  toggleLike: () => {
    const { track } = usePlayer.getState();
    if (track) run(api.setLiked([track.id], !track.liked));
  },
  play: (ids: number[], start: number | undefined, context?: PlayContext, shuffle?: true) =>
    run(api.playTracks(ids, { start, shuffle, context })),
  enqueue: (ids: number[], first: boolean) =>
    run(
      api.enqueue(ids, first).then(() => {
        const what = ids.length === 1 ? "Song" : `${ids.length} songs`;
        toast(first ? `${what} will play next` : `${what} added to the queue`);
      }),
    ),
};
