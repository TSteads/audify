/** The yearly look back on the user's own listening. */
import { create } from "zustand";

import { api } from "../lib/api";
import type { Recap } from "../lib/types";
import { useLibrary } from "./library";
import { getSettings, updateSettings } from "./settings";
import { toast, toastError, useUi } from "./ui";

/** With fewer songs than this there is no story to tell yet. */
export const ENOUGH_SONGS = 5;

/** The year whose look back is out: from December until the end of January. */
export function wrappedYear(now = new Date()): number | null {
  if (now.getMonth() === 11) return now.getFullYear();
  return now.getMonth() === 0 ? now.getFullYear() - 1 : null;
}

/** The story that is open right now. */
export const useWrapped = create<{ open: Recap | null }>(() => ({ open: null }));

export async function openWrapped(year: number): Promise<void> {
  try {
    const open = await api.recap(year);
    useWrapped.setState({ open });
  } catch (error) {
    toastError(error);
  }
}

export function closeWrapped(): void {
  useWrapped.setState({ open: null });
}

/** Opens the story by itself, once a year. */
export async function announceWrapped(): Promise<void> {
  const year = wrappedYear();
  const { wrappedSeen, hiddenHome, onlineCovers } = getSettings();
  if (year === null || wrappedSeen >= year || hiddenHome.includes("wrapped")) return;
  // One thing at a time.
  if (onlineCovers === "ask" || useUi.getState().dialog || useWrapped.getState().open) return;
  try {
    const recap = await api.recap(year);
    if (recap.songs < ENOUGH_SONGS) return;
    updateSettings({ wrappedSeen: year });
    useWrapped.setState({ open: recap });
  } catch (error) {
    console.error(error);
  }
}

/** Makes a playlist of the year's songs, or adds what it does not have yet. */
export async function saveTopSongs(recap: Recap): Promise<boolean> {
  const name = `Top Songs ${recap.year}`;
  try {
    const existing = useLibrary.getState().playlists.find((p) => p.name === name);
    if (!existing) {
      await api.createPlaylist(name, null, recap.playlist);
      toast(`“${name}” is now in your playlists`);
      return true;
    }
    const present = new Set(await api.alreadyInPlaylist(existing.id, recap.playlist));
    const missing = recap.playlist.filter((id) => !present.has(id));
    if (missing.length) await api.addToPlaylist(existing.id, missing);
    toast(missing.length ? `“${name}” is up to date` : `“${name}” already has these songs`);
    return true;
  } catch (error) {
    toastError(error);
    return false;
  }
}
