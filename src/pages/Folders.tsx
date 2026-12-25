import { ChevronRight, Ellipsis, Folder as FolderIcon, FolderPlus, ListMusic, Plus } from "lucide-react";

import type { Scroller } from "../App";
import { CardGrid, FolderCard, PlaylistCard } from "../components/Cards";
import { EmptyState, IconButton } from "../components/controls";
import { folderMenu, newFolder, newPlaylist } from "../components/menus";
import { count } from "../lib/format";
import type { Folder } from "../lib/types";
import { useLibrary } from "../state/library";
import { navigate } from "../state/nav";
import { openMenuBelow } from "../state/ui";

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

export function PlaylistsPage({ scroller }: { scroller: Scroller }) {
  const playlists = useLibrary((s) => s.playlists);
  const sorted = [...playlists].sort((a, b) => a.name.localeCompare(b.name));
  return (
    <>
      <header className="page-head split">
        <div>
          <h1>Playlists</h1>
          {playlists.length > 0 && <p>{count(playlists.length, "playlist")}</p>}
        </div>
        <CreateButtons folder={null} />
      </header>
      {playlists.length === 0 ? (
        <EmptyState icon={ListMusic} title="No playlists yet">
          Create one here, or drag songs to the playlist area in the sidebar.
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
  if (items.length === 0) {
    return parent === null ? (
      <EmptyState icon={FolderIcon} title="No folders yet">
        Folders keep playlists together. They can also hold other folders.
      </EmptyState>
    ) : (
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
        <h1>Folders</h1>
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
