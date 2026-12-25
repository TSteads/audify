import {
  ChevronRight,
  Clock3,
  Disc3,
  Folder as FolderIcon,
  FolderOpen,
  Globe,
  Heart,
  House,
  Import,
  Library,
  ListMusic,
  type LucideIcon,
  Plus,
  Search,
  UserRound,
  X,
} from "lucide-react";
import { useMemo } from "react";

import { api } from "../lib/api";
import type { Folder, ItemKind, Playlist } from "../lib/types";
import { type DragPayload, type DropPlace, startDrag, useDropTarget } from "../state/drag";
import { isBusy, useImports } from "../state/imports";
import { useLibrary } from "../state/library";
import { navigate, type Route, routeKey, useRoute } from "../state/nav";
import { usePlayer } from "../state/player";
import { useSetting } from "../state/settings";
import { attempt, openMenu, openMenuBelow, requestSearchFocus, useUi } from "../state/ui";
import { PlaylistArtwork } from "./Artwork";
import { Equaliser, IconButton } from "./controls";
import { addToPlaylist, folderMenu, newFolder, newPlaylist, playlistMenu } from "./menus";

interface NavItem {
  id: string;
  label: string;
  icon: LucideIcon;
  route: Route;
  active: (route: Route) => boolean;
}

const isTab = (route: Route, ...tabs: string[]) => route.page === "library" && tabs.includes(route.tab);

export const NAV_ITEMS: NavItem[] = [
  { id: "home", label: "Home", icon: House, route: { page: "home" }, active: (r) => r.page === "home" },
  { id: "search", label: "Search", icon: Search, route: { page: "search", query: "" }, active: (r) => r.page === "search" },
  { id: "library", label: "Your Library", icon: Library, route: { page: "library", tab: "songs" }, active: (r) => isTab(r, "songs", "genres", "added") || r.page === "genre" },
  { id: "albums", label: "Albums", icon: Disc3, route: { page: "library", tab: "albums" }, active: (r) => isTab(r, "albums") || r.page === "album" },
  { id: "artists", label: "Artists", icon: UserRound, route: { page: "library", tab: "artists" }, active: (r) => isTab(r, "artists") || r.page === "artist" },
  { id: "playlists", label: "Playlists", icon: ListMusic, route: { page: "playlists" }, active: (r) => r.page === "playlists" },
  { id: "folders", label: "Folders", icon: FolderIcon, route: { page: "folders" }, active: (r) => r.page === "folders" },
  { id: "recent", label: "Recently Played", icon: Clock3, route: { page: "recent" }, active: (r) => r.page === "recent" },
  { id: "liked", label: "Liked Songs", icon: Heart, route: { page: "liked" }, active: (r) => r.page === "liked" },
  { id: "online", label: "Online Links", icon: Globe, route: { page: "online", tab: "songs" }, active: (r) => r.page === "online" },
  { id: "import", label: "Import Music", icon: Import, route: { page: "import" }, active: (r) => r.page.startsWith("import") },
];

export function Sidebar() {
  const route = useRoute();
  const hidden = useSetting("hiddenSidebar");
  return (
    <nav className="sidebar panel" aria-label="Main">
      <ul className="nav-list">
        {NAV_ITEMS.filter((item) => item.id === "home" || !hidden.includes(item.id)).map((item) => {
          const Icon = item.icon;
          const active = item.active(route);
          return (
            <li key={item.id}>
              <button
                type="button"
                className="nav-item"
                aria-current={active ? "page" : undefined}
                onClick={() => {
                  if (item.id === "search") {
                    if (route.page !== "search") navigate(item.route);
                    requestSearchFocus();
                  } else navigate(item.route);
                }}
              >
                <Icon size={18} strokeWidth={active ? 2.3 : 1.9} />
                {item.label}
              </button>
            </li>
          );
        })}
      </ul>
      {!hidden.includes("tree") && <Tree />}
      <ReviewStatus />
      <ImportStatus />
    </nav>
  );
}

type TreeItem = { kind: "folder"; item: Folder } | { kind: "playlist"; item: Playlist };

function Tree() {
  const { folders, playlists } = useLibrary();
  const children = useMemo(() => {
    const map = new Map<number | null, TreeItem[]>();
    const add = (parent: number | null, entry: TreeItem) => {
      map.set(parent, [...(map.get(parent) ?? []), entry]);
    };
    for (const item of folders) add(item.parentId, { kind: "folder", item });
    for (const item of playlists) add(item.folderId, { kind: "playlist", item });
    for (const list of map.values()) list.sort((a, b) => a.item.position - b.item.position);
    return map;
  }, [folders, playlists]);

  // Dropping below the list moves an item out of its folder.
  const root = useDropTarget("tree:root", {
    accepts: (payload) => {
      if (payload.type === "playlist" || payload.type === "folder") return ["inside"];
      return payload.type === "tracks" ? ["inside"] : [];
    },
    drop: (payload) => {
      if (payload.type === "tracks") newPlaylist(null, payload.ids);
      else if (payload.type !== "queue") {
        void attempt(api.moveItem(payload.type, payload.id, null, null));
      }
    },
  });

  return (
    <section className="tree" aria-label="Your playlists">
      <header className="tree-head">
        <h2>Your playlists</h2>
        <IconButton
          icon={Plus}
          size={17}
          label="Create a playlist or folder"
          onClick={(event) =>
            openMenuBelow(event.currentTarget, [
              { label: "New playlist", icon: <ListMusic size={16} />, run: () => newPlaylist() },
              { label: "New folder", icon: <FolderIcon size={16} />, run: () => newFolder() },
            ])
          }
        />
      </header>
      <div className="tree-scroll" data-scroller {...root}>
        {children.size === 0 ? (
          <div className="tree-empty">
            <p>Create a playlist, or drag songs here to start one.</p>
            <button type="button" className="button small" onClick={() => newPlaylist()}>
              New playlist
            </button>
          </div>
        ) : (
          <TreeLevel parent={null} depth={0} items={children} />
        )}
      </div>
    </section>
  );
}

function TreeLevel({
  parent,
  depth,
  items,
}: {
  parent: number | null;
  depth: number;
  items: Map<number | null, TreeItem[]>;
}) {
  const siblings = items.get(parent) ?? [];
  if (siblings.length === 0 && parent !== null) {
    return (
      <p className="tree-hint" style={{ "--depth": depth } as React.CSSProperties}>
        Empty
      </p>
    );
  }
  return (
    <ul>
      {siblings.map((entry, i) => {
        const after = siblings[i + 1];
        const next: [ItemKind, number] | null = after ? [after.kind, after.item.id] : null;
        return (
          <li key={`${entry.kind}:${entry.item.id}`}>
            <TreeRow entry={entry} parent={parent} next={next} depth={depth} />
            {entry.kind === "folder" && entry.item.expanded && (
              <TreeLevel parent={entry.item.id} depth={depth + 1} items={items} />
            )}
          </li>
        );
      })}
    </ul>
  );
}

function TreeRow({
  entry,
  parent,
  next,
  depth,
}: {
  entry: TreeItem;
  parent: number | null;
  next: [ItemKind, number] | null;
  depth: number;
}) {
  const { kind, item } = entry;
  const route = { page: kind, id: item.id } as Route;
  const key = routeKey(route);
  const active = routeKey(useRoute()) === key;
  const playingHere = usePlayer((s) => s.context?.key === key && s.track !== null);
  const playing = usePlayer((s) => playingHere && s.playing);

  const drop = useDropTarget(`tree:${key}`, {
    accepts: (payload: DragPayload): DropPlace[] => {
      if (payload.type === "tracks") return kind === "playlist" ? ["inside"] : [];
      if (payload.type === "queue") return [];
      if (payload.type === kind && payload.id === item.id) return [];
      return kind === "folder" ? ["before", "inside", "after"] : ["before", "after"];
    },
    drop: (payload, place) => {
      if (payload.type === "tracks") {
        if (kind === "playlist") void addToPlaylist(item, payload.ids);
      } else if (payload.type !== "queue") {
        const [target, before] =
          place === "inside"
            ? ([item.id, null] as const)
            : ([parent, place === "before" ? ([kind, item.id] as [ItemKind, number]) : next] as const);
        void attempt(api.moveItem(payload.type, payload.id, target, before));
      }
    },
  });

  return (
    <div
      className="tree-row"
      style={{ "--depth": depth } as React.CSSProperties}
      data-active={active || undefined}
      data-current={playingHere || undefined}
      onPointerDown={(event) =>
        startDrag(event, () => ({ type: kind, id: item.id, label: item.name }), ".tree-toggle")
      }
      onContextMenu={(event) => {
        event.preventDefault();
        openMenu(event, kind === "folder" ? folderMenu(item) : playlistMenu(item));
      }}
      {...drop}
    >
      {kind === "folder" && (
        <button
          type="button"
          className="tree-toggle"
          aria-label={item.expanded ? `Collapse ${item.name}` : `Expand ${item.name}`}
          aria-expanded={item.expanded}
          onClick={() => void attempt(api.setFolderExpanded(item.id, !item.expanded))}
        >
          <ChevronRight size={14} />
        </button>
      )}
      <button
        type="button"
        className="tree-link"
        aria-current={active ? "page" : undefined}
        onClick={() => navigate(route)}
        onDoubleClick={() => {
          if (kind === "folder") void attempt(api.setFolderExpanded(item.id, !item.expanded));
        }}
      >
        {kind === "folder" ? (
          item.expanded ? <FolderOpen size={17} /> : <FolderIcon size={17} />
        ) : (
          <PlaylistArtwork playlist={item} />
        )}
        <span className="tree-name">{item.name}</span>
        {playingHere && <Equaliser playing={playing} />}
      </button>
    </div>
  );
}

/** The imports that are busy, unless one of them is on screen. */
function ReviewStatus() {
  const route = useRoute();
  const batches = useImports((s) => s.batches);
  const busy = batches.filter(
    (b) => isBusy(b) && !(route.page === "importBatch" && route.id === b.id),
  );
  if (busy.length === 0) return null;
  const batch = busy[busy.length - 1];
  const done = batch.total - (batch.counts.ready ?? 0) - (batch.counts.working ?? 0);
  const share = batch.state === "running" && batch.total ? done / batch.total : null;
  return (
    <div className="import-status" role="status">
      <div className="import-status-head">
        <button
          type="button"
          className="text-link strong"
          onClick={() => navigate({ page: "importBatch", id: batch.id })}
        >
          {batch.state === "reading" ? "Reading" : "Importing"} {batch.name}
        </button>
        <IconButton
          icon={X}
          size={15}
          label="Stop"
          onClick={() => void attempt(api.importCancel(batch.id))}
        />
      </div>
      <div className="progress" data-indeterminate={share === null || undefined}>
        <div style={share === null ? undefined : { width: `${share * 100}%` }} />
      </div>
      <p>
        {batch.state === "reading"
          ? `${batch.total.toLocaleString()} found`
          : `${done.toLocaleString()} of ${batch.total.toLocaleString()}`}
        {busy.length > 1 && ` · ${busy.length - 1} more waiting`}
      </p>
    </div>
  );
}

function ImportStatus() {
  const progress = useUi((s) => s.importing);
  if (!progress) return null;
  const { phase, total, done, added, current, rescan } = progress;
  const title =
    phase === "finding" ? "Looking for music…" : phase === "checking" ? "Checking files…" : rescan ? "Scanning folders…" : "Importing music…";
  return (
    <div className="import-status" role="status">
      <div className="import-status-head">
        <strong>{title}</strong>
        <IconButton
          icon={X}
          size={15}
          label="Stop"
          onClick={() => void attempt(api.cancelImport())}
        />
      </div>
      <div className="progress" data-indeterminate={!total || undefined}>
        <div style={total ? { width: `${(done / total) * 100}%` } : undefined} />
      </div>
      <p title={current}>
        {total ? `${done.toLocaleString()} of ${total.toLocaleString()}` : "One moment"}
        {added > 0 && ` · ${added.toLocaleString()} added`}
      </p>
    </div>
  );
}
