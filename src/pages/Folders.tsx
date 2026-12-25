import { ChevronRight, Ellipsis, Folder as FolderIcon, FolderPlus, ListMusic, Plus } from "lucide-react";

import { useState } from "react";

import type { Scroller } from "../App";
import { CardGrid, FolderCard, InstalledCard, PlaylistCard } from "../components/Cards";
import { EmptyState, IconButton } from "../components/controls";
import { folderMenu, newFolder, newPlaylist } from "../components/menus";
import { OWN, ServiceTabs, usePicked } from "../components/ServiceTabs";
import { count } from "../lib/format";
import type { Folder, Playlist } from "../lib/types";
import { playlistServices, useLibrary } from "../state/library";
import { navigate } from "../state/nav";
import { openMenuBelow } from "../state/ui";
import { FilterField } from "./Library";

function CreateButtons({ folder }: { folder: number | null }) {
  return (
    <div className="page-actions">
      <button type="button" className="button" onClick={() => newFolder(folder)}>
        <FolderPlus size={16} /> New folder
      </button>
      <button type="button" className="button primary" onClick={() => newPlaylist(folder)}>
        <Plus size={16} /> New playlist
      </button>
    </div>
  );
}

const PLAYLIST_ORDERS: { label: string; compare: (a: Playlist, b: Playlist) => number }[] = [
  { label: "Name", compare: (a, b) => a.name.localeCompare(b.name) },
  { label: "Recently added", compare: (a, b) => b.createdAt - a.createdAt || b.id - a.id },
  { label: "Recently changed", compare: (a, b) => b.updatedAt - a.updatedAt },
  { label: "Most songs", compare: (a, b) => b.trackCount - a.trackCount },
];

export function PlaylistsPage({ scroller }: { scroller: Scroller }) {
  const playlists = useLibrary((s) => s.playlists);
  const [order, setOrder] = useState(0);
  const [filter, setFilter] = useState("");
  const counts = playlistServices(playlists);
  const service = usePicked("playlists", counts);
  const wanted = filter.trim().toLowerCase();
  const sorted = playlists
    .filter((p) => !service || (p.service ?? OWN) === service)
    .filter((p) => p.name.toLowerCase().includes(wanted))
    .sort(PLAYLIST_ORDERS[order].compare);
  return (
    <>
      <header className="page-head split">
        <div>
          <h1>Playlists</h1>
        </div>
        <CreateButtons folder={null} />
      </header>
      {playlists.length === 0 ? (
        <EmptyState icon={ListMusic} title="No playlists yet">
          Create one here, or drag songs to the playlist area in the sidebar.
        </EmptyState>
      ) : (
        <>
          <ServiceTabs
            place="playlists"
            available={counts}
            counts={counts}
            picked={service}
            own="Made in Audify"
          />
          <div className="toolbar">
            <span className="toolbar-note">{count(sorted.length, "playlist")}</span>
            <span className="spacer" />
            <FilterField value={filter} onChange={setFilter} />
            <select
              className="select"
              aria-label="Sort by"
              value={order}
              onChange={(event) => setOrder(Number(event.target.value))}
            >
              {PLAYLIST_ORDERS.map(({ label }, i) => (
                <option key={label} value={i}>
                  {label}
                </option>
              ))}
            </select>
          </div>
          {sorted.length === 0 ? (
            <EmptyState icon={ListMusic} title="No matches">
              No playlist here matches “{filter.trim()}”.
            </EmptyState>
          ) : (
            <CardGrid
              items={sorted}
              keyOf={(p) => p.id}
              render={(p) => <PlaylistCard playlist={p} />}
              scroller={scroller}
            />
          )}
        </>
      )}
    </>
  );
}

function FolderContents({ parent, scroller }: { parent: number | null; scroller: Scroller }) {
  const { folders, playlists } = useLibrary();
  const items = [
    ...folders
      .filter((f) => f.parentId === parent)
      .map((f) => ({ key: `f${f.id}`, position: f.position, card: <FolderCard folder={f} /> })),
    // The top level shows folders only; loose playlists have their own page.
    ...playlists
      .filter((p) => parent !== null && p.folderId === parent)
      .map((p) => ({ key: `p${p.id}`, position: p.position, card: <PlaylistCard playlist={p} /> })),
  ].sort((a, b) => a.position - b.position);
  if (parent === null) {
    // Audify's own folder comes first and always exists.
    items.unshift({ key: "installed", position: -1, card: <InstalledCard /> });
  }
  if (items.length === 0) {
    return (
      <EmptyState icon={FolderIcon} title="This folder is empty">
        Create something here, or drag playlists onto the folder in the sidebar.
      </EmptyState>
    );
  }
  return (
    <CardGrid items={items} keyOf={(i) => i.key} render={(i) => i.card} scroller={scroller} />
  );
}

export function FoldersPage({ scroller }: { scroller: Scroller }) {
  return (
    <>
      <header className="page-head split">
        <div>
          <h1>Folders</h1>
          <p>Folders keep playlists together. “Installed” holds the music files on this PC.</p>
        </div>
        <CreateButtons folder={null} />
      </header>
      <FolderContents parent={null} scroller={scroller} />
    </>
  );
}

export function FolderPage({ id, scroller }: { id: number; scroller: Scroller }) {
  const folders = useLibrary((s) => s.folders);
  const folder = folders.find((f) => f.id === id);
  if (!folder) {
    return (
      <EmptyState icon={FolderIcon} title="This folder is no longer here">
        It may have been deleted.
      </EmptyState>
    );
  }
  const path: Folder[] = [];
  let parent = folders.find((f) => f.id === folder.parentId);
  while (parent) {
    path.unshift(parent);
    const next: number | null = parent.parentId;
    parent = folders.find((f) => f.id === next);
  }
  return (
    <>
      <nav className="breadcrumbs" aria-label="Folder path">
        <button type="button" onClick={() => navigate({ page: "folders" })}>
          Folders
        </button>
        {path.map((f) => (
          <span key={f.id}>
            <ChevronRight size={13} />
            <button type="button" onClick={() => navigate({ page: "folder", id: f.id })}>
              {f.name}
            </button>
          </span>
        ))}
      </nav>
      <header className="page-head split">
        <h1>
          {folder.name}
          <IconButton
            icon={Ellipsis}
            size={20}
            label="Folder options"
            onClick={(event) => openMenuBelow(event.currentTarget, folderMenu(folder))}
          />
        </h1>
        <CreateButtons folder={id} />
      </header>
      <FolderContents parent={id} scroller={scroller} />
    </>
  );
}
