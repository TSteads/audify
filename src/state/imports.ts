/** Imports with a review, the connected accounts, and what they share. */
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";

import { api } from "../lib/api";
import { count } from "../lib/format";
import type { Account, ImportBatch, ImportItem, ImportUpdate, RemoteList, Service } from "../lib/types";
import { currentRoute, leave, navigate } from "./nav";
import { attempt, toast, toastError } from "./ui";

interface ImportsStore {
  /** Newest first. */
  batches: ImportBatch[];
  /** Items of the imports that were opened, by import and item. */
  items: Record<number, Map<number, ImportItem>>;
  accounts: Account[];
  /** What the accounts offer, kept while the app is open. */
  lists: Partial<Record<Service, RemoteList[]>>;
}

export const useImports = create<ImportsStore>(() => ({
  batches: [],
  items: {},
  accounts: [],
  lists: {},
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

function receive({ batch, items }: ImportUpdate): void {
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
  if (route.page === "import" || (route.page === "importBatch" && route.id === batch.id)) return;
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
    ["matched", "matched"],
    ["linked", "saved as links"],
    ["duplicate", "skipped"],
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

export async function loadLists(service: Service): Promise<void> {
  const lists = await api.accountLists(service);
  useImports.setState((s) => ({ lists: { ...s.lists, [service]: lists } }));
}

export const SOURCES: Record<string, string> = {
  files: "Files",
  folder: "Folder",
  scan: "Computer search",
  rescan: "Music folders",
  url: "Link",
  spotify: "Spotify",
  soundcloud: "SoundCloud",
};

export const SERVICES: Record<string, string> = {
  spotify: "Spotify",
  soundcloud: "SoundCloud",
  youtube: "YouTube",
  archive: "archive.org",
  web: "the web",
};
