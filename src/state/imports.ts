/** Imports with a review, the connected accounts, and what they share. */
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";

import { api } from "../lib/api";
import { count } from "../lib/format";
import type {
  Account,
  ImportBatch,
  ImportItem,
  ImportSteps,
  ImportUpdate,
  RemoteList,
  Service,
  SongList,
} from "../lib/types";
import { currentRoute, leave, navigate } from "./nav";
import { attempt, errorText, toast, toastError } from "./ui";

interface ImportsStore {
  /** Newest first. */
  batches: ImportBatch[];
  /** Items of the imports that were opened, by import and item. */
  items: Record<number, Map<number, ImportItem>>;
  /** How far running imports are, where that is known. */
  steps: Record<number, ImportSteps | null>;
  accounts: Account[];
  /** What the accounts offer, kept while the app is open. */
  lists: Partial<Record<Service, RemoteList[]>>;
  /** Why the last sign-in did not work. */
  signInError: string | null;
  /** Lists copied from a website or an app, until they are imported. */
  copied: CopiedList[];
}

export interface CopiedList {
  key: number;
  picked: boolean;
  list: SongList;
}

export const useImports = create<ImportsStore>(() => ({
  batches: [],
  items: {},
  steps: {},
  accounts: [],
  lists: {},
  signInError: null,
  copied: [],
}));

export const isBusy = (batch: ImportBatch) => batch.state === "reading" || batch.state === "running";

export async function startImports(): Promise<void> {
  await listen<ImportUpdate>("import", ({ payload }) => receive(payload));
  await listen<Account[]>("accounts", ({ payload }) => setAccounts(payload));
  await listen<number>("songs-found", ({ payload }) =>
    toast(`${count(payload, "saved song")} found in your library and put in place`),
  );
  const [batches, accounts] = await Promise.all([api.importBatches(), api.accounts()]);
  useImports.setState({ batches, accounts });
}

function setAccounts(accounts: Account[]): void {
  useImports.setState((s) => {
    const lists = { ...s.lists };
    for (const account of accounts) if (!account.connected) delete lists[account.service];
    return { accounts, lists };
  });
}

/** From 0 to 1, or null while nobody knows how much there is. */
export function shareOf(steps: ImportSteps | null | undefined): number | null {
  return steps && steps.total > 0 ? Math.min(1, steps.done / steps.total) : null;
}

function receive({ batch, items, progress }: ImportUpdate): void {
  useImports.setState((s) => ({ steps: { ...s.steps, [batch.id]: isBusy(batch) ? progress : null } }));
  const { batches, items: known } = useImports.getState();
  const previous = batches.find((b) => b.id === batch.id);
  const next = previous
    ? batches.map((b) => (b.id === batch.id ? batch : b))
    : [batch, ...batches].sort((a, b) => b.id - a.id);
  if (known[batch.id] && items.length > 0) {
    const merged = new Map(known[batch.id]);
    for (const item of items) merged.set(item.id, item);
    useImports.setState({ batches: next, items: { ...known, [batch.id]: merged } });
  } else {
    useImports.setState({ batches: next });
  }
  if (previous && isBusy(previous) && !isBusy(batch)) finished(previous, batch);
}

/** Tells the user, unless they are looking at the import anyway. */
function finished(before: ImportBatch, batch: ImportBatch): void {
  const route = currentRoute();
  // These pages show how their imports are going.
  if (["import", "importService", "importPlayer"].includes(route.page)) return;
  if (route.page === "importBatch" && route.id === batch.id) return;
  const open = { label: "Show", run: () => navigate({ page: "importBatch", id: batch.id }) };
  if (before.state === "reading") {
    toast(`“${batch.name}” is ready to import`, { action: open });
  } else {
    toast(`“${batch.name}”: ${outcome(batch) || "nothing imported"}`, {
      action: open,
      tone: batch.counts.failed ? "error" : "info",
    });
  }
}

/** "12 added, 3 matched, 1 failed" */
export function outcome({ counts }: ImportBatch): string {
  const parts: [string, string][] = [
    ["added", "added"],
    ["matched", "on this PC"],
    ["linked", "ready to play"],
    ["duplicate", "already in your library"],
    ["failed", "failed"],
  ];
  return parts
    .filter(([status]) => counts[status])
    .map(([status, word]) => `${counts[status].toLocaleString()} ${word}`)
    .join(", ");
}

export async function loadItems(batch: number): Promise<void> {
  const items = await api.importItems(batch);
  useImports.setState((s) => ({
    items: { ...s.items, [batch]: new Map(items.map((item) => [item.id, item])) },
  }));
}

export function putItems(batch: number, items: ImportItem[]): void {
  useImports.setState((s) => {
    const merged = new Map(s.items[batch]);
    for (const item of items) merged.set(item.id, item);
    return { items: { ...s.items, [batch]: merged } };
  });
}

/** Starts reading something and opens the review. */
export async function review(start: Promise<number>): Promise<boolean> {
  try {
    navigate({ page: "importBatch", id: await start });
    return true;
  } catch (error) {
    toastError(error);
    return false;
  }
}

export async function removeImport(id: number): Promise<void> {
  if (!(await attempt(api.importRemove(id)))) return;
  useImports.setState((s) => {
    const { [id]: _, ...items } = s.items;
    return { batches: s.batches.filter((b) => b.id !== id), items };
  });
  leave({ page: "importBatch", id });
}

const loading: Partial<Record<Service, Promise<RemoteList[]>>> = {};

/** Asks an account what it offers. Only once at a time. */
export function loadLists(service: Service): Promise<RemoteList[]> {
  return (loading[service] ??= api
    .accountLists(service)
    .then((lists) => {
      useImports.setState((s) => ({ lists: { ...s.lists, [service]: lists } }));
      return lists;
    })
    .finally(() => delete loading[service]));
}

/** Starts importing lists of an account. Resolves to the imports. */
export async function importLists(service: Service, lists: RemoteList[]): Promise<number[]> {
  const started: number[] = [];
  for (const list of lists) {
    const ok = await attempt(api.importReadList(service, list).then((id) => void started.push(id)));
    if (!ok) break;
  }
  return started;
}

/** Every playlist, album and like. Ones from before are brought up to date. */
export async function importEverything(service: Service): Promise<number[]> {
  const lists = await loadLists(service);
  return importLists(service, lists.filter((list) => list.count !== 0));
}

/** Opens the service's own sign-in page. Audify comes back by itself. */
export async function signIn({ service, name }: Account): Promise<boolean> {
  useImports.setState({ signInError: null });
  try {
    await api.accountConnect(service);
    toast(`${name} is connected`);
    return true;
  } catch (error) {
    useImports.setState({ signInError: errorText(error) });
    return false;
  }
}

let nextCopy = 1;

const sameSongs = (a: SongList, b: SongList) =>
  a.songs.length === b.songs.length && a.songs.every((song, i) => song.url === b.songs[i].url);

/** Keeps a copied list. Returns false if it was there already. */
export function keepCopied(list: SongList): boolean {
  const { copied } = useImports.getState();
  const known = copied.find(
    ({ list: l }) => l.service === list.service && (list.id ? l.id === list.id : sameSongs(l, list)),
  );
  if (known && sameSongs(known.list, list)) return false;
  if (known) {
    // The same page again, now with everything loaded.
    const next = { ...known, picked: true, list: { ...list, name: known.list.name } };
    useImports.setState({ copied: copied.map((c) => (c === known ? next : c)) });
  } else {
    useImports.setState({ copied: [...copied, { key: nextCopy++, picked: true, list }] });
  }
  return true;
}

export const SOURCES: Record<string, string> = {
  files: "Files",
  folder: "Folder",
  scan: "Computer search",
  rescan: "Music folders",
  url: "Link",
  app: "Another app",
  spotify: "Spotify",
  soundcloud: "SoundCloud",
  youtube: "YouTube",
};

export const SERVICES: Record<string, string> = {
  spotify: "Spotify",
  soundcloud: "SoundCloud",
  youtube: "YouTube",
  archive: "archive.org",
  web: "the web",
};
