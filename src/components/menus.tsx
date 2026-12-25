/** Context menus for songs, albums, playlists and folders. */
import {
  Disc3,
  ExternalLink,
  FilePenLine,
  FolderInput,
  FolderOpen,
  FolderPlus,
  Heart,
  HeartOff,
  ImageIcon,
  ImageOff,
  ListEnd,
  ListMusic,
  ListPlus,
  ListStart,
  ListX,
  Pencil,
  Play,
  Plus,
  Search,
  Shuffle,
  Trash2,
  UserRound,
  UserRoundCheck,
  Users,
} from "lucide-react";

import { api } from "../lib/api";
import { count } from "../lib/format";
import type { Album, Folder, Playlist, Track, TrackSource } from "../lib/types";
import { AUDIO_EXTENSIONS, pickImage } from "../state/importing";
import { SERVICES } from "../state/imports";
import { trackCache, useLibrary } from "../state/library";
import { leave, navigate, routeKey } from "../state/nav";
import { player } from "../state/player";
import { attempt, type MenuItem, openDialog, toast, toastError } from "../state/ui";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";

const icon = 16;
const separator: MenuItem = { type: "separator" };

// ---- Shared actions --------------------------------------------------------

export function newPlaylist(folder: number | null = null, tracks: number[] = [], suggestion = ""): void {
  openDialog({
    type: "prompt",
    title: "New playlist",
    label: "Name",
    value: suggestion,
    confirm: "Create",
    run: async (name) => {
      const id = await api.createPlaylist(name, folder, tracks);
      if (tracks.length === 0) navigate({ page: "playlist", id });
      else toast(`${count(tracks.length, "song")} added to “${name.trim()}”`);
    },
  });
}

export function newFolder(parent: number | null = null): void {
  openDialog({
    type: "prompt",
    title: "New folder",
    label: "Name",
    value: "",
    confirm: "Create",
    run: (name) => api.createFolder(name, parent),
  });
}

/** Adds songs, asking first when some are in the playlist already. */
export async function addToPlaylist(playlist: Playlist, ids: number[]): Promise<void> {
  try {
    const existing = await api.alreadyInPlaylist(playlist.id, ids);
    const add = async (tracks: number[]) => {
      if (tracks.length === 0) return;
      await api.addToPlaylist(playlist.id, tracks);
      toast(`${count(tracks.length, "song")} added to “${playlist.name}”`);
    };
    if (existing.length === 0) return await add(ids);
    const fresh = ids.filter((id) => !existing.includes(id));
    openDialog({
      type: "confirm",
      title: "Already in this playlist",
      text:
        ids.length === 1
          ? `This song is already in “${playlist.name}”.`
          : `${count(existing.length, "song")} of ${ids.length} are already in “${playlist.name}”.`,
      confirm: ids.length === 1 ? "Add anyway" : "Add",
      option: ids.length > 1 && fresh.length > 0 ? "Skip songs that are already there" : undefined,
      run: (skip) => add(skip ? fresh : ids),
    });
  } catch (error) {
    toastError(error);
  }
}

export function playlistChoices(ids: () => Promise<number[]>, suggestion = ""): MenuItem[] {
  const { playlists } = useLibrary.getState();
  return [
    {
      label: "New playlist…",
      icon: <Plus size={icon} />,
      run: () => ids().then((tracks) => newPlaylist(null, tracks, suggestion), toastError),
    },
    ...(playlists.length ? [separator] : []),
    ...playlists.map((playlist) => ({
      label: playlist.name,
      icon: <ListMusic size={icon} />,
      run: () => void ids().then((tracks) => addToPlaylist(playlist, tracks), toastError),
    })),
  ];
}

export function removeFromLibrary(tracks: Track[]): void {
  const ids = tracks.map((t) => t.id);
  const copies = tracks.filter((t) => t.managed).length;
  openDialog({
    type: "confirm",
    title: tracks.length === 1 ? "Remove this song?" : `Remove ${tracks.length} songs?`,
    text:
      (tracks.length === 1 ? `“${tracks[0].title}” leaves` : "They leave") +
      " your library, playlists and history. Your original files are not touched.",
    confirm: "Remove",
    danger: true,
    option: copies
      ? copies === 1
        ? "Also move Audify’s copy of the file to the Recycle Bin"
        : `Also move Audify’s ${copies} copied files to the Recycle Bin`
      : undefined,
    run: async (deleteCopies) => {
      const problems = await api.removeTracks(ids, deleteCopies);
      if (problems.length) toast(problems[0], { tone: "error" });
      else toast(`${count(ids.length, "song")} removed`);
    },
  });
}

/** Lets the user say which song in the library an online song is. */
export function findOwnCopy(onlineId: number, title: string): void {
  openDialog({
    type: "findSong",
    title: `Which song is “${title}”?`,
    query: title,
    run: (track) => api.linkOnlineSong(onlineId, track),
  });
}

export async function locateFile(track: Track): Promise<void> {
  try {
    const path = await open({
      title: `Find “${track.title}”`,
      filters: [{ name: "Music", extensions: AUDIO_EXTENSIONS }],
    });
    if (path) await attempt(api.locateTrack(track.id, path), "The song is available again");
  } catch (error) {
    toastError(error);
  }
}

// ---- Songs -----------------------------------------------------------------

export interface SongMenuOptions {
  /** Set inside a playlist, to offer removal from it. */
  playlist?: { id: number; entries: number[] };
}

function artistItem(track: Track): MenuItem {
  const { artistId, artists } = track;
  const label = "Go to artist";
  if (artists.length < 2) {
    const id = artists[0]?.id ?? artistId;
    return { label, icon: <UserRound size={icon} />, run: () => navigate({ page: "artist", id }) };
  }
  return {
    label,
    icon: <Users size={icon} />,
    children: [
      ...artists.map(({ id, name }) => ({
        label: name,
        icon: <UserRound size={icon} />,
        run: () => navigate({ page: "artist", id }),
      })),
      // Names such as “Simon & Garfunkel” are one act.
      ...(artists.filter((a) => track.artist.includes(a.name)).length > 1
        ? [
            separator,
            {
              label: `“${track.artist}” is one artist`,
              icon: <UserRoundCheck size={icon} />,
              run: () => void attempt(api.splitArtist(artistId, false)),
            },
          ]
        : []),
    ],
  };
}

export async function songMenu(ids: number[], options: SongMenuOptions = {}): Promise<MenuItem[]> {
  const cached = ids.map((id) => trackCache.peek(id));
  const tracks = cached.every((t) => t !== undefined)
    ? (cached as Track[])
    : await trackCache.fetch(ids);
  const single = tracks.length === 1 ? tracks[0] : null;
  const allLiked = tracks.every((t) => t.liked);
  const { playlist } = options;

  return [
    { label: "Play next", icon: <ListStart size={icon} />, run: () => player.enqueue(ids, true) },
    { label: "Add to queue", icon: <ListEnd size={icon} />, run: () => player.enqueue(ids, false) },
    {
      label: "Add to playlist",
      icon: <ListPlus size={icon} />,
      children: playlistChoices(() => Promise.resolve(ids)),
    },
    {
      label: allLiked ? "Remove from Liked Songs" : "Add to Liked Songs",
      icon: allLiked ? <HeartOff size={icon} /> : <Heart size={icon} />,
      run: () => void attempt(api.setLiked(ids, !allLiked)),
    },
    separator,
    ...(single
      ? ([
          artistItem(single),
          {
            label: "Go to album",
            icon: <Disc3 size={icon} />,
            disabled: single.albumId === null,
            run: () => navigate({ page: "album", id: single.albumId! }),
          },
          separator,
        ] satisfies MenuItem[])
      : []),
    {
      label: single ? "Edit details…" : `Edit ${ids.length} songs…`,
      icon: <FilePenLine size={icon} />,
      run: () => openDialog({ type: "editTracks", ids }),
    },
    ...(single?.missing
      ? [{ label: "Find missing file…", icon: <Search size={icon} />, run: () => void locateFile(single) }]
      : single?.service
        ? [
            {
              label: `Open on ${SERVICES[single.service]}`,
              icon: <ExternalLink size={icon} />,
              run: () => void attempt(openUrl(single.url!)),
            },
            {
              label: "Use my own file…",
              icon: <Search size={icon} />,
              run: () => findOwnCopy(single.onlineId!, single.title),
            },
          ]
      : single
        ? [
            {
              label: "Show in Explorer",
              icon: <FolderOpen size={icon} />,
              run: () => void attempt(api.revealInExplorer(single.path)),
            },
          ]
        : []),
    separator,
    ...(playlist
      ? [
          {
            label: "Remove from this playlist",
            icon: <ListX size={icon} />,
            run: () => void attempt(api.removeFromPlaylist(playlist.id, playlist.entries)),
          },
        ]
      : []),
    {
      label: "Remove from library…",
      icon: <Trash2 size={icon} />,
      danger: true,
      run: () => removeFromLibrary(tracks),
    },
  ];
}

// ---- Collections -----------------------------------------------------------

const idsOf = (source: TrackSource) => api.trackIds(source).then((result) => result.ids);

/** Keeps shuffle as it is, unless asked to turn it on. */
export async function playSource(source: TrackSource, key: string, label: string, shuffle?: true) {
  try {
    const ids = await idsOf(source);
    if (ids.length === 0) return toast("There are no songs here yet");
    player.play(ids, undefined, { key, label }, shuffle);
  } catch (error) {
    toastError(error);
  }
}

function playbackItems(source: TrackSource, key: string, label: string): MenuItem[] {
  const enqueue = (first: boolean) => () =>
    void idsOf(source).then((ids) => ids.length && player.enqueue(ids, first), toastError);
  return [
    { label: "Play", icon: <Play size={icon} />, run: () => void playSource(source, key, label) },
    { label: "Shuffle", icon: <Shuffle size={icon} />, run: () => void playSource(source, key, label, true) },
    { label: "Play next", icon: <ListStart size={icon} />, run: enqueue(true) },
    { label: "Add to queue", icon: <ListEnd size={icon} />, run: enqueue(false) },
  ];
}

export function collectionMenu(source: TrackSource, key: string, label: string): MenuItem[] {
  return [
    ...playbackItems(source, key, label),
    {
      label: "Add to playlist",
      icon: <ListPlus size={icon} />,
      children: playlistChoices(() => idsOf(source), label),
    },
  ];
}

async function setAlbumArtwork(id: number, path: string | null): Promise<void> {
  await attempt(
    api.setAlbumArtwork(id, path).then((problems) => {
      if (problems.length) toast(problems[0], { tone: "error" });
    }),
  );
}

export function albumMenu(album: Album): MenuItem[] {
  const source: TrackSource = { type: "album", id: album.id };
  return [
    ...collectionMenu(source, routeKey({ page: "album", id: album.id }), album.title),
    separator,
    {
      label: "Go to artist",
      icon: <UserRound size={icon} />,
      run: () => navigate({ page: "artist", id: album.artistId }),
    },
    {
      label: "Edit album details…",
      icon: <FilePenLine size={icon} />,
      run: () => idsOf(source).then((ids) => openDialog({ type: "editTracks", ids }), toastError),
    },
    {
      label: "Change artwork…",
      icon: <ImageIcon size={icon} />,
      run: () =>
        void pickImage().then((path) => {
          if (path) void setAlbumArtwork(album.id, path);
        }),
    },
    ...(album.artwork
      ? [
          {
            label: "Remove artwork",
            icon: <ImageOff size={icon} />,
            run: () => void setAlbumArtwork(album.id, null),
          },
        ]
      : []),
  ];
}

/** Every folder a playlist or folder could move to, indented by depth. */
function folderChoices(move: (parent: number | null) => void, exclude?: number): MenuItem[] {
  const { folders } = useLibrary.getState();
  const items: MenuItem[] = [];
  const walk = (parent: number | null, depth: number) => {
    for (const folder of folders.filter((f) => f.parentId === parent && f.id !== exclude)) {
      items.push({
        label: `${"    ".repeat(depth)}${folder.name}`,
        icon: <FolderInput size={icon} />,
        run: () => move(folder.id),
      });
      walk(folder.id, depth + 1);
    }
  };
  walk(null, 0);
  return [
    { label: "No folder", run: () => move(null) },
    ...(items.length ? [separator, ...items] : []),
  ];
}

export function playlistMenu(playlist: Playlist): MenuItem[] {
  const route = { page: "playlist", id: playlist.id } as const;
  return [
    ...playbackItems({ type: "playlist", id: playlist.id }, routeKey(route), playlist.name),
    separator,
    {
      label: "Edit details…",
      icon: <Pencil size={icon} />,
      run: () => openDialog({ type: "editPlaylist", playlist }),
    },
    {
      label: "Move to folder",
      icon: <FolderInput size={icon} />,
      children: folderChoices((parent) =>
        void attempt(api.moveItem("playlist", playlist.id, parent, null)),
      ),
    },
    separator,
    {
      label: "Delete playlist…",
      icon: <Trash2 size={icon} />,
      danger: true,
      run: () =>
        openDialog({
          type: "confirm",
          title: `Delete “${playlist.name}”?`,
          text: "The playlist is deleted. Its songs stay in your library.",
          confirm: "Delete",
          danger: true,
          run: async () => {
            await api.deletePlaylist(playlist.id);
            leave(route);
          },
        }),
    },
  ];
}

export function folderMenu(folder: Folder): MenuItem[] {
  const { playlists, folders } = useLibrary.getState();
  const hasContents =
    playlists.some((p) => p.folderId === folder.id) || folders.some((f) => f.parentId === folder.id);
  return [
    { label: "New playlist here…", icon: <ListPlus size={icon} />, run: () => newPlaylist(folder.id) },
    { label: "New folder here…", icon: <FolderPlus size={icon} />, run: () => newFolder(folder.id) },
    separator,
    {
      label: "Rename…",
      icon: <Pencil size={icon} />,
      run: () =>
        openDialog({
          type: "prompt",
          title: "Rename folder",
          label: "Name",
          value: folder.name,
          confirm: "Rename",
          run: (name) => api.renameFolder(folder.id, name),
        }),
    },
    {
      label: "Move to folder",
      icon: <FolderInput size={icon} />,
      children: folderChoices(
        (parent) => void attempt(api.moveItem("folder", folder.id, parent, null)),
        folder.id,
      ),
    },
    separator,
    {
      label: "Delete folder…",
      icon: <Trash2 size={icon} />,
      danger: true,
      run: () =>
        openDialog({
          type: "confirm",
          title: `Delete “${folder.name}”?`,
          text: hasContents
            ? "Playlists and folders inside it move up one level."
            : "The folder is empty.",
          confirm: "Delete",
          danger: true,
          option: hasContents ? "Delete everything inside it as well" : undefined,
          run: async (deleteContents) => {
            await api.deleteFolder(folder.id, deleteContents);
            leave({ page: "folder", id: folder.id });
          },
        }),
    },
  ];
}
