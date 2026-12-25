/** Mirrors the data structures in `src-tauri/src`. */

export interface Track {
  id: number;
  path: string;
  managed: boolean;
  title: string;
  artistId: number;
  artist: string;
  albumId: number | null;
  album: string | null;
  albumArtist: string | null;
  genre: string | null;
  year: number | null;
  trackNo: number | null;
  discNo: number | null;
  duration: number;
  format: string;
  bitrate: number | null;
  sampleRate: number | null;
  fileSize: number;
  artwork: string | null;
  color: string | null;
  addedAt: number;
  liked: boolean;
  playCount: number;
  lastPlayedAt: number | null;
  missing: boolean;
}

export interface Album {
  id: number;
  title: string;
  artistId: number;
  artist: string;
  year: number | null;
  artwork: string | null;
  color: string | null;
  trackCount: number;
  duration: number;
  addedAt: number;
}

export interface Artist {
  id: number;
  name: string;
  trackCount: number;
  albumCount: number;
  artwork: string | null;
  color: string | null;
}

export interface Genre {
  name: string;
  trackCount: number;
  artwork: string | null;
  color: string | null;
}

export interface Playlist {
  id: number;
  name: string;
  description: string;
  artwork: string | null;
  color: string | null;
  covers: string[];
  folderId: number | null;
  position: number;
  trackCount: number;
  duration: number;
  createdAt: number;
  updatedAt: number;
}

export interface Folder {
  id: number;
  name: string;
  parentId: number | null;
  position: number;
  expanded: boolean;
}

export type ItemKind = "playlist" | "folder";

export type TrackSource =
  | { type: "all" | "liked" | "recentlyAdded" | "recentlyPlayed" | "missing" }
  | { type: "genre"; name: string }
  | { type: "artist" | "album" | "playlist"; id: number };

export type SortKey =
  | "default"
  | "title"
  | "artist"
  | "album"
  | "addedAt"
  | "duration"
  | "year"
  | "playCount";

export interface Sort {
  key: SortKey;
  desc: boolean;
}

export interface TrackIds {
  ids: number[];
  entries: number[] | null;
  duration: number;
}

export interface SearchResults {
  songs: TrackIds;
  albums: Album[];
  artists: Artist[];
  genres: Genre[];
  playlists: number[];
}

export interface LibraryStats {
  tracks: number;
  albums: number;
  artists: number;
  liked: number;
  missing: number;
  duration: number;
  size: number;
}

export type Repeat = "off" | "all" | "one";

/** What playback was started from, so that place can show it is playing. */
export interface PlayContext {
  key: string;
  label: string;
}

export interface PlayerState {
  playing: boolean;
  track: Track | null;
  uid: number | null;
  position: number;
  duration: number;
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeat: Repeat;
  context: PlayContext | null;
  hasNext: boolean;
  queueLength: number;
  queueVersion: number;
}

export interface QueueItem {
  uid: number;
  trackId: number;
  manual: boolean;
}

export interface QueueView {
  items: QueueItem[];
  index: number;
}

export interface DeviceInfo {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface Shortcut {
  app: string;
  global: string;
}

/** The parts of the interface that can be given a colour, besides the accent. */
export type ColourRole =
  | "background"
  | "sidebar"
  | "panel"
  | "player"
  | "controls"
  | "text"
  | "muted";

export interface Settings {
  theme: "dark" | "light" | "system";
  accent: string;
  /** Only the colours the user changed. */
  darkColours: Partial<Record<ColourRole, string>>;
  lightColours: Partial<Record<ColourRole, string>>;
  density: "comfortable" | "compact";
  seekbar: "waveform" | "line";
  artworkColors: boolean;
  zoom: number;
  animations: boolean;

  hiddenSidebar: string[];
  hiddenHome: string[];
  compactPlayer: boolean;
  startPage: "home" | "library" | "last";
  closeToTray: boolean;
  minimizeToTray: boolean;
  autostart: boolean;
  startMinimized: boolean;
  notifications: boolean;

  rememberVolume: boolean;
  defaultVolume: number;
  crossfade: number;
  gapless: boolean;
  defaultShuffle: "remember" | "on" | "off";
  defaultRepeat: "remember" | Repeat;
  outputDevice: string | null;
  rememberPosition: boolean;
  resumeOnLaunch: boolean;
  autoContinue: boolean;

  libraryPath: string;
  importMode: "ask" | "copy" | "reference";
  autoScan: "off" | "startup" | "periodic";
  duplicates: "off" | "exact" | "similar";
  inferFromFilename: boolean;
  writeTags: "never" | "managed" | "all";
  folderArtwork: boolean;
  artworkSize: number;

  shortcuts: Record<string, Shortcut>;
}

export interface MusicFolder {
  id: number;
  path: string;
  lastScanAt: number | null;
  trackCount: number;
  available: boolean;
}

export interface ImportProgress {
  rescan: boolean;
  phase: "finding" | "checking" | "reading";
  total: number;
  done: number;
  added: number;
  current: string;
}

export interface ImportSummary {
  rescan: boolean;
  added: number;
  updated: number;
  relinked: number;
  newlyMissing: number;
  duplicateCount: number;
  failedCount: number;
  /** Where the details are. */
  batchId: number | null;
  cancelled: boolean;
  error: string | null;
}

export type Destination =
  | { type: "none" }
  | { type: "existing"; id: number }
  | { type: "new"; name: string };

export interface ImportOptions {
  copy: boolean;
  skipDuplicates: boolean;
  watch: boolean;
  playlist: Destination;
  rights: boolean;
}

export interface ImportBatch {
  id: number;
  source: string;
  name: string;
  url: string | null;
  artworkUrl: string | null;
  origin: string | null;
  state: "reading" | "review" | "running" | "done";
  error: string | null;
  options: ImportOptions;
  playlistId: number | null;
  earlierPlaylistId: number | null;
  createdAt: number;
  counts: Partial<Record<string, number>> & Record<string, number>;
  total: number;
}

export interface ImportItem {
  id: number;
  batchId: number;
  position: number;
  kind: "file" | "download" | "link" | "artist";
  status: "ready" | "working" | "added" | "matched" | "linked" | "duplicate" | "failed";
  title: string;
  artist: string | null;
  album: string | null;
  duration: number | null;
  artworkId: string | null;
  artworkUrl: string | null;
  service: string | null;
  url: string | null;
  path: string | null;
  /** The creator offers a download on the page itself. */
  offered: boolean;
  note: string | null;
  matchId: number | null;
  matchLevel: "exists" | "good" | "check" | "chosen" | null;
  trackId: number | null;
  progress: number | null;
}

export interface ImportUpdate {
  batch: ImportBatch;
  items: ImportItem[];
}

export type Service = "spotify" | "soundcloud";

export interface Account {
  service: Service;
  name: string;
  /** Signing in is possible, as an app registration is known. */
  ready: boolean;
  builtIn: boolean;
  clientId: string;
  needsSecret: boolean;
  redirectUri: string;
  connecting: boolean;
  connected: boolean;
  user: string | null;
  userUrl: string | null;
  imageUrl: string | null;
}

export interface RemoteList {
  kind: "playlist" | "likedPlaylist" | "album" | "liked" | "artists";
  id: string;
  name: string;
  owner: string | null;
  count: number | null;
  url: string | null;
  artworkUrl: string | null;
}

export interface Place {
  path: string;
  name: string;
  kind: "folder" | "app" | "drive";
}

/** A song known by its details and a link. */
export interface OnlineSong {
  id: number;
  service: string;
  url: string;
  title: string;
  artist: string | null;
  album: string | null;
  duration: number | null;
  artworkUrl: string | null;
  offered: boolean;
  /** The same song in the library, once it is there. */
  trackId: number | null;
  addedAt: number;
  place: number | null;
}

export interface OnlineArtist {
  id: number;
  service: string;
  url: string;
  name: string;
  artworkUrl: string | null;
  artistId: number | null;
}

/** Absent fields stay as they are; null clears them. */
export interface TrackEdit {
  title?: string;
  artist?: string | null;
  album?: string | null;
  albumArtist?: string | null;
  genre?: string | null;
  year?: number | null;
  trackNo?: number | null;
  discNo?: number | null;
  artwork?: string | null;
}

export interface LibraryChange {
  tracks: boolean;
  playlists: boolean;
  history: boolean;
  liked: boolean;
}

export interface AppInfo {
  version: string;
  repository: string | null;
  artworkDir: string;
}
