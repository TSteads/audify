import { create } from "zustand";

import type { Service } from "../lib/types";

export type LibraryTab = "songs" | "artists" | "albums" | "genres" | "added";

export type Route =
  | { page: "home" | "playlists" | "folders" | "recent" | "liked" | "missing" }
  | { page: "import" | "importScan" }
  | { page: "importService"; service: Service }
  | { page: "importBatch"; id: number }
  | { page: "online"; tab: "songs" | "artists" }
  | { page: "library"; tab: LibraryTab }
  | { page: "search"; query: string }
  | { page: "artist" | "album" | "playlist" | "folder"; id: number }
  | { page: "genre"; name: string }
  | { page: "settings"; tab: string };

interface Entry {
  key: number;
  route: Route;
  scroll: number;
}

interface NavStore {
  entries: Entry[];
  index: number;
}

const LAST_ROUTE = "audify.lastRoute";
let nextKey = 1;

export const useNav = create<NavStore>(() => ({
  entries: [{ key: 0, route: { page: "home" }, scroll: 0 }],
  index: 0,
}));

export function useRoute(): Route {
  return useNav((s) => s.entries[s.index].route);
}

export function currentRoute(): Route {
  const { entries, index } = useNav.getState();
  return entries[index].route;
}

/** Identifies a place, and doubles as the play context of its songs. */
export function routeKey(route: Route): string {
  switch (route.page) {
    case "artist":
    case "album":
    case "playlist":
    case "folder":
    case "importBatch":
      return `${route.page}:${route.id}`;
    case "genre":
      return `genre:${route.name}`;
    case "importService":
      return `import:${route.service}`;
    case "library":
      return `library:${route.tab}`;
    default:
      return route.page;
  }
}

export function navigate(route: Route, options: { replace?: boolean } = {}): void {
  const { entries, index } = useNav.getState();
  const current = entries[index];
  if (JSON.stringify(current.route) === JSON.stringify(route)) return;
  localStorage.setItem(LAST_ROUTE, JSON.stringify(route));
  if (options.replace) {
    const next = [...entries];
    next[index] = { ...current, route };
    useNav.setState({ entries: next });
  } else {
    const next = [...entries.slice(0, index + 1), { key: nextKey++, route, scroll: 0 }].slice(-100);
    useNav.setState({ entries: next, index: next.length - 1 });
  }
}

export function goBack(): void {
  useNav.setState((s) => ({ index: Math.max(0, s.index - 1) }));
}

export function goForward(): void {
  useNav.setState((s) => ({ index: Math.min(s.entries.length - 1, s.index + 1) }));
}

export function rememberScroll(key: number, scroll: number): void {
  const entry = useNav.getState().entries.find((e) => e.key === key);
  if (entry) entry.scroll = scroll;
}

/** Leaves pages whose subject was just deleted. */
export function leave(route: Route): void {
  const key = routeKey(route);
  const { entries, index } = useNav.getState();
  const kept = entries.filter((e) => routeKey(e.route) !== key);
  const before = entries.slice(0, index + 1).filter((e) => routeKey(e.route) !== key).length;
  if (kept.length === 0) {
    useNav.setState({ entries: [{ key: nextKey++, route: { page: "home" }, scroll: 0 }], index: 0 });
  } else {
    useNav.setState({ entries: kept, index: Math.max(0, before - 1) });
  }
}

export function openStartPage(startPage: string): void {
  let route: Route = { page: "home" };
  if (startPage === "library") route = { page: "library", tab: "songs" };
  if (startPage === "last") {
    try {
      const saved = JSON.parse(localStorage.getItem(LAST_ROUTE) ?? "null") as Route | null;
      if (saved?.page && saved.page !== "search") route = saved;
    } catch {
      // A damaged entry just means starting at home.
    }
  }
  useNav.setState({ entries: [{ key: nextKey++, route, scroll: 0 }], index: 0 });
}
