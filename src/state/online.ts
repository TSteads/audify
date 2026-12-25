/** Playlists that are imported from a link.
 *
 *  YouTube and SoundCloud list the songs of a public playlist in their own
 *  players. Such a list is read there first, see `OnlinePlayer.tsx`, and then
 *  imported like any other.
 */
import { create } from "zustand";

import { api } from "../lib/api";
import type { OpenList, SongList } from "../lib/types";
import { review } from "./imports";
import { errorText, toast, toastError } from "./ui";

export interface LinkJob {
  key: number;
  name: string;
  /** What the player has to read. Not set for anything else. */
  list: OpenList | null;
  /** How many songs the player has found so far, and will find if it knows. */
  found: number;
  total: number | null;
  /** The import, once the songs are known. */
  batch: number | null;
  error: string | null;
  /** Something to know about the finished import. */
  note: string | null;
}

export const useOnline = create<{ jobs: LinkJob[] }>(() => ({ jobs: [] }));

export const isReading = (job: LinkJob) => job.batch === null && job.error === null;

/** The list that is read right now. They take turns. */
export const readingNow = (jobs: LinkJob[]) => jobs.find((job) => job.list && isReading(job));

/** YouTube's player never lists more than this. */
const MOST_LISTED = 200;

let nextJob = 1;

function add(job: Partial<LinkJob> & { name: string }): void {
  const base = { key: nextJob++, list: null, found: 0, total: null, batch: null, error: null, note: null };
  useOnline.setState((s) => ({ jobs: [...s.jobs, { ...base, ...job }] }));
}

export function updateJob(key: number, change: Partial<LinkJob>): void {
  useOnline.setState((s) => ({
    jobs: s.jobs.map((job) => (job.key === key ? { ...job, ...change } : job)),
  }));
}

export function removeJob(key: number): void {
  useOnline.setState((s) => ({ jobs: s.jobs.filter((job) => job.key !== key) }));
}

/** Imports playlists, likes, songs and files by their links. Returns whether
 *  the links were taken. */
export async function importLinks(text: string): Promise<boolean> {
  const links = [...new Set(text.split(/\s+/).filter(Boolean))];
  const others: string[] = [];
  let lists = 0;
  for (const link of links) {
    try {
      const list = await api.onlineList(link);
      if (list) add({ name: list.name, list });
      else others.push(link);
      if (list) lists++;
    } catch (error) {
      if (links.length === 1) {
        toastError(error);
        return false;
      }
      add({ name: link, error: errorText(error) });
    }
  }
  if (others.length === 0) return true;
  // Songs and files are looked at before they are imported.
  if (others.length === links.length) return review(api.importReadLinks(others.join("\n")));
  try {
    add({ name: "Songs", batch: await api.importReadLinks(others.join("\n")) });
    return true;
  } catch (error) {
    toastError(error);
    return lists > 0;
  }
}

/** The player has listed everything, so the import can start. */
export async function finishReading(job: LinkJob, songs: SongList["songs"]): Promise<void> {
  const { service, kind, id, url } = job.list!;
  const note =
    service === "youtube" && songs.length === MOST_LISTED
      ? `YouTube only lists the first ${MOST_LISTED} songs of a playlist here. For the rest, use “Import via browser”.`
      : null;
  try {
    const batch = await api.importSongs({ service, kind, id, name: job.name, url, songs });
    updateJob(job.key, { batch, note });
  } catch (error) {
    failReading(job, errorText(error));
  }
}

export function failReading(job: LinkJob, message: string): void {
  updateJob(job.key, { error: message });
  toast(`“${job.name}” could not be read: ${message}`, { tone: "error" });
}
