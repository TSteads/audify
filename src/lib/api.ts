/** Typed access to the backend commands in `src-tauri/src/commands.rs`. */
import { invoke } from "@tauri-apps/api/core";

import type {
  Account,
  Album,
  AppInfo,
  Artist,
  Copied,
  DiscordStatus,
  DeviceInfo,
  Folder,
  Genre,
  ImportBatch,
  ImportItem,
  ImportOptions,
  ImportProgress,
  ItemKind,
  LibraryStats,
  MusicFolder,
  MusicPlayer,
  OnlineArtist,
  OnlineReport,
  OnlineSong,
  OpenList,
  Place,
  PlayContext,
  PlayerList,
  PlayerState,
  Playlist,
  Profile,
  QueueView,
  Recap,
  RemoteList,
  Repeat,
  SearchResults,
  Service,
  Settings,
  SongList,
  Sort,
  Track,
  TrackEdit,
  TrackIds,
  TrackSource,
} from "./types";

export const api = {
  appReady: () => invoke<void>("app_ready"),
  appInfo: () => invoke<AppInfo>("app_info"),
  revealInExplorer: (path: string) => invoke<void>("reveal_in_explorer", { path }),
  openLibraryFolder: () => invoke<void>("open_library_folder"),
  openMini: () => invoke<void>("open_mini"),
  closeMini: () => invoke<void>("close_mini"),
  toggleMini: () => invoke<void>("toggle_mini"),
  allowPreview: (path: string) => invoke<void>("allow_preview", { path }),

  dataFolder: () => invoke<string>("data_folder"),
  /** Deletes everything Audify stores and restarts it. */
  deleteData: (copies: boolean) => invoke<void>("delete_data", { copies }),

  profiles: () => invoke<Profile[]>("profiles_saved"),
  saveProfile: (name: string) => invoke<Profile>("profile_save", { name }),
  exportProfile: (path: string) => invoke<Profile>("profile_export", { path }),
  readProfile: (path: string) => invoke<Profile>("profile_read", { path }),
  /** Restarts Audify, unless only the settings are taken over. */
  useProfile: (path: string, onlySettings: boolean) =>
    invoke<Settings>("profile_use", { path, onlySettings }),
  deleteProfile: (path: string) => invoke<void>("profile_delete", { path }),

  settings: () => invoke<Settings>("get_settings"),
  previewEqualiser: (bands: number[]) => invoke<void>("preview_equaliser", { bands }),
  discordStatus: () => invoke<DiscordStatus>("discord_status"),
  updateSettings: (patch: Partial<Settings>) => invoke<Settings>("update_settings", { patch }),
  resetSettings: () => invoke<Settings>("reset_settings"),

  stats: () => invoke<LibraryStats>("library_stats"),
  recap: (year: number) => invoke<Recap>("recap", { year }),
  /** The years with music, newest first. */
  recapYears: () => invoke<number[]>("recap_years"),
  trackIds: (
    source: TrackSource,
    sort?: Sort | null,
    filter?: string,
    service?: string | null,
  ) =>
    invoke<TrackIds>("track_ids", { source, sort, filter, service }),
  tracks: (ids: number[]) => invoke<Track[]>("get_tracks", { ids }),
  albums: (service?: string | null) => invoke<Album[]>("get_albums", { service }),
  recentAlbums: (limit: number) => invoke<Album[]>("recent_albums", { limit }),
  album: (id: number) => invoke<Album | null>("get_album", { id }),
  artistAlbums: (id: number) => invoke<Album[]>("artist_albums", { id }),
  artists: (service?: string | null) => invoke<Artist[]>("get_artists", { service }),
  artist: (id: number) => invoke<Artist | null>("get_artist", { id }),
  /** Resolves to the artist to show afterwards. */
  splitArtist: (id: number, split: boolean) =>
    invoke<number | null>("split_artist", { id, split }),
  genres: (service?: string | null) => invoke<Genre[]>("get_genres", { service }),
  search: (query: string, sort?: Sort | null) => invoke<SearchResults>("search", { query, sort }),
  waveform: (id: number) => invoke<number[]>("get_waveform", { id }),

  importPaths: (paths: string[], copy: boolean, playlist: number | null, watch: boolean) =>
    invoke<void>("import_paths", { paths, copy, playlist, watch }),
  rescan: () => invoke<void>("rescan"),
  cancelImport: () => invoke<void>("cancel_import"),
  importProgress: () => invoke<ImportProgress | null>("import_progress"),
  musicFolders: () => invoke<MusicFolder[]>("music_folders"),
  addMusicFolder: (path: string) => invoke<void>("add_music_folder", { path }),
  removeMusicFolder: (id: number, removeSongs: boolean) =>
    invoke<void>("remove_music_folder", { id, removeSongs }),

  importBatches: () => invoke<ImportBatch[]>("import_batches"),
  importItems: (batch: number) => invoke<ImportItem[]>("import_items", { batch }),
  importReadFiles: (
    source: "files" | "folder" | "scan",
    paths: string[],
    options: { shortest?: number; playlist?: number | null } = {},
  ) => invoke<number>("import_read_files", { source, paths, ...options }),
  importReadLinks: (text: string) => invoke<number>("import_read_links", { text }),
  /** Services with an app on this PC. */
  mediaApps: () => invoke<string[]>("media_apps"),
  /** Music links on the clipboard; never any other text. */
  copiedLinks: (service: string | null = null) => invoke<string[]>("copied_links", { service }),
  importReadList: (service: Service, list: RemoteList) =>
    invoke<number>("import_read_list", { service, list }),
  /** The playlist or likes that were just copied from a service. */
  copiedList: (service: Service) => invoke<Copied>("copied_list", { service }),
  spotifyExport: (paths: string[]) => invoke<SongList[]>("spotify_export", { paths }),
  importSongs: (list: SongList) => invoke<number>("import_songs", { list }),
  /** The Music folder and the iTunes library, where they exist. */
  playerPlaces: () => invoke<[string | null, string | null]>("player_places"),
  playerLists: (player: MusicPlayer, place: string | null) =>
    invoke<PlayerList[]>("player_lists", { player, place }),
  importPlayerLists: (player: MusicPlayer, place: string | null, ids: string[], copy: boolean) =>
    invoke<number[]>("import_player_lists", { player, place, ids, copy }),
  importStart: (batch: number, items: number[], options: ImportOptions) =>
    invoke<void>("import_start", { batch, items, options }),
  importRetry: (batch: number) => invoke<void>("import_retry", { batch }),
  importCancel: (batch: number) => invoke<void>("import_cancel", { batch }),
  importRemove: (batch: number) => invoke<void>("import_remove", { batch }),
  importSetMatch: (item: number, track: number | null) =>
    invoke<ImportItem>("import_set_match", { item, track }),
  importAcceptMatches: (batch: number) => invoke<ImportItem[]>("import_accept_matches", { batch }),
  scanPlaces: () => invoke<Place[]>("scan_places"),

  accounts: () => invoke<Account[]>("accounts"),
  accountConfigure: (service: Service, clientId: string, secret: string | null) =>
    invoke<void>("account_configure", { service, clientId, secret }),
  accountConnect: (service: Service) => invoke<void>("account_connect", { service }),
  accountCancel: () => invoke<void>("account_cancel"),
  accountDisconnect: (service: Service) => invoke<boolean>("account_disconnect", { service }),
  accountLists: (service: Service) => invoke<RemoteList[]>("account_lists", { service }),

  onlineSongs: () => invoke<OnlineSong[]>("online_songs"),
  /** The list behind a link, or nothing if the link is something else. */
  onlineList: (link: string) => invoke<OpenList | null>("online_list", { link }),
  onlineReport: (token: number, turn: number, report: OnlineReport) =>
    invoke<void>("online_report", { token, turn, report }),
  onlineArtists: () => invoke<OnlineArtist[]>("online_artists"),
  linkOnlineSong: (song: number, track: number) =>
    invoke<void>("link_online_song", { song, track }),
  removeOnlineSongs: (ids: number[]) => invoke<void>("remove_online_songs", { ids }),
  removeOnlineArtist: (id: number) => invoke<void>("remove_online_artist", { id }),

  editTracks: (ids: number[], edit: TrackEdit) => invoke<string[]>("edit_tracks", { ids, edit }),
  setAlbumArtwork: (id: number, path: string | null) =>
    invoke<string[]>("set_album_artwork", { id, path }),
  setLiked: (ids: number[], liked: boolean) => invoke<void>("set_liked", { ids, liked }),
  removeTracks: (ids: number[], deleteCopies: boolean) =>
    invoke<string[]>("remove_tracks", { ids, deleteCopies }),
  locateTrack: (id: number, path: string) => invoke<void>("locate_track", { id, path }),

  organisation: () => invoke<{ playlists: Playlist[]; folders: Folder[] }>("organisation"),
  createPlaylist: (name: string, folder: number | null = null, tracks: number[] = []) =>
    invoke<number>("create_playlist", { name, folder, tracks }),
  updatePlaylist: (id: number, change: { name?: string; description?: string }) =>
    invoke<void>("update_playlist", { id, ...change }),
  setPlaylistArtwork: (id: number, path: string | null) =>
    invoke<void>("set_playlist_artwork", { id, path }),
  deletePlaylist: (id: number) => invoke<void>("delete_playlist", { id }),
  addToPlaylist: (id: number, tracks: number[]) => invoke<void>("add_to_playlist", { id, tracks }),
  alreadyInPlaylist: (id: number, tracks: number[]) =>
    invoke<number[]>("already_in_playlist", { id, tracks }),
  removeFromPlaylist: (id: number, entries: number[]) =>
    invoke<void>("remove_from_playlist", { id, entries }),
  moveInPlaylist: (id: number, entries: number[], before: number | null) =>
    invoke<void>("move_in_playlist", { id, entries, before }),
  setPlaylistOrder: (id: number, entries: number[]) =>
    invoke<void>("set_playlist_order", { id, entries }),
  createFolder: (name: string, parent: number | null = null) =>
    invoke<number>("create_folder", { name, parent }),
  renameFolder: (id: number, name: string) => invoke<void>("rename_folder", { id, name }),
  setFolderExpanded: (id: number, expanded: boolean) =>
    invoke<void>("set_folder_expanded", { id, expanded }),
  deleteFolder: (id: number, deleteContents: boolean) =>
    invoke<void>("delete_folder", { id, deleteContents }),
  moveItem: (
    kind: ItemKind,
    id: number,
    parent: number | null,
    before: [ItemKind, number] | null,
  ) => invoke<void>("move_item", { kind, id, parent, before }),

  playerState: () => invoke<PlayerState>("player_state"),
  queue: () => invoke<QueueView>("get_queue"),
  playTracks: (
    ids: number[],
    options: { start?: number; shuffle?: boolean; context?: PlayContext } = {},
  ) => invoke<void>("play_tracks", { ids, ...options }),
  play: () => invoke<void>("play"),
  pause: () => invoke<void>("pause"),
  togglePlay: () => invoke<void>("toggle_play"),
  next: () => invoke<void>("next"),
  previous: () => invoke<void>("previous"),
  seek: (seconds: number) => invoke<void>("seek", { seconds }),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  changeVolume: (delta: number) => invoke<void>("change_volume", { delta }),
  toggleMute: () => invoke<void>("toggle_mute"),
  setShuffle: (shuffle: boolean) => invoke<void>("set_shuffle", { shuffle }),
  setRepeat: (repeat: Repeat) => invoke<void>("set_repeat", { repeat }),
  enqueue: (ids: number[], first: boolean) => invoke<void>("enqueue", { ids, first }),
  queueJump: (uid: number) => invoke<void>("queue_jump", { uid }),
  queueRemove: (uids: number[]) => invoke<void>("queue_remove", { uids }),
  queueMove: (uid: number, before: number | null) => invoke<void>("queue_move", { uid, before }),
  queueClear: () => invoke<void>("queue_clear"),
  outputDevices: () => invoke<DeviceInfo[]>("output_devices"),
};
