/** Library data: change tracking, queries, the song cache, and playlists. */
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { create } from "zustand";

import { api } from "../lib/api";
import type { Folder, LibraryChange, Playlist, Track } from "../lib/types";
import { errorText, toastError } from "./ui";

export type Topic = keyof LibraryChange;

interface LibraryStore {
  versions: Record<Topic, number>;
  playlists: Playlist[];
  folders: Folder[];
}

export const useLibrary = create<LibraryStore>(() => ({
  versions: { tracks: 0, playlists: 0, history: 0, liked: 0 },
  playlists: [],
  folders: [],
}));

export async function startLibrary(): Promise<void> {
  await listen<LibraryChange>("library", ({ payload }) => {
    const { versions } = useLibrary.getState();
    const next = { ...versions };
    for (const topic of Object.keys(next) as Topic[]) if (payload[topic]) next[topic]++;
    useLibrary.setState({ versions: next });
    if (payload.playlists) loadOrganisation().catch(toastError);
    if (payload.tracks || payload.history || payload.liked) trackCache.invalidate();
  });
  await loadOrganisation();
}

let organisationRequest = 0;

async function loadOrganisation(): Promise<void> {
  const request = ++organisationRequest;
  const { playlists, folders } = await api.organisation();
  // Skip answers that a newer request has overtaken.
  if (request === organisationRequest) useLibrary.setState({ playlists, folders });
}

/** How many playlists come from each music service. */
export function playlistServices(playlists: Playlist[]): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const { service } of playlists) {
    const key = service ?? "files";
    counts[key] = (counts[key] ?? 0) + 1;
  }
  return counts;
}

export function usePlaylist(id: number): Playlist | undefined {
  return useLibrary((s) => s.playlists.find((p) => p.id === id));
}

export interface Query<T> {
  data: T | undefined;
  error: string | null;
}

/**
 * Loads data and keeps it current. It loads again when `key` changes or when
 * one of the topics does; meanwhile the previous data for the same key stays.
 */
export function useQuery<T>(key: string, load: () => Promise<T>, topics: Topic[]): Query<T> {
  const version = useLibrary((s) => topics.reduce((sum, t) => sum + s.versions[t], 0));
  const [result, setResult] = useState<Query<T> & { key: string }>({
    key,
    data: undefined,
    error: null,
  });
  const loader = useRef(load);
  loader.current = load;

  useEffect(() => {
    let active = true;
    loader.current().then(
      (data) => active && setResult({ key, data, error: null }),
      (error) => active && setResult({ key, data: undefined, error: errorText(error) }),
    );
    return () => {
      active = false;
    };
  }, [key, version]);

  return result.key === key ? result : { data: undefined, error: null };
}

/**
 * Songs by id. Lists only hold ids; each visible row asks for its song here,
 * and requests made in the same moment are fetched together.
 */
class TrackCache {
  private tracks = new Map<number, { track: Track; generation: number }>();
  private wanted = new Set<number>();
  private listeners = new Set<() => void>();
  private scheduled = false;
  generation = 0;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  peek(id: number): Track | undefined {
    return this.tracks.get(id)?.track;
  }

  /** Marks everything as outdated. Old data stays visible until replaced. */
  invalidate() {
    this.generation++;
    if (this.tracks.size > 5000) this.tracks.clear();
    this.emit();
  }

  want(id: number) {
    if (this.tracks.get(id)?.generation === this.generation) return;
    this.wanted.add(id);
    if (this.scheduled) return;
    this.scheduled = true;
    queueMicrotask(() => {
      this.scheduled = false;
      const ids = [...this.wanted];
      this.wanted.clear();
      this.fetch(ids).catch(toastError);
    });
  }

  async fetch(ids: number[]): Promise<Track[]> {
    const generation = this.generation;
    const tracks = await api.tracks(ids);
    for (const track of tracks) this.tracks.set(track.id, { track, generation });
    this.emit();
    return tracks;
  }

  private emit() {
    for (const listener of this.listeners) listener();
  }
}

export const trackCache = new TrackCache();

export function useTrack(id: number | null): Track | undefined {
  const track = useSyncExternalStore(trackCache.subscribe, () =>
    id === null ? undefined : trackCache.peek(id),
  );
  const generation = useSyncExternalStore(trackCache.subscribe, () => trackCache.generation);
  useEffect(() => {
    if (id !== null) trackCache.want(id);
  }, [id, generation]);
  return track;
}
