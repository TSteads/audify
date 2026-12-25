/** Mirrors the data structures in `src-tauri/src`. */

export interface Track {
  id: number;
  path: string;
  managed: boolean;
  title: string;
  artistId: number;
  artist: string;
  /** The artists one by one, with the guests the title names. */
  artists: Credit[];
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
  /** Set for songs that a service plays, such as "youtube". */
  onlineId: number | null;
  service: string | null;
  url: string | null;
}

/** One of the artists of a song or an album. */
export interface Credit {
  id: number;
  name: string;
}

export interface Album {
  id: number;
  title: string;
  artistId: number;
  artist: string;
  /** Only filled in for a single album. */
  artists: Credit[];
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
  /** How often the user played their songs, and for how many seconds. */
  plays: number;
  seconds: number;
  /** The name could stand for several artists. */
  divisible: boolean;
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
  /** The music service it was imported from. */
  service: string | null;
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
  | { type: "all" | "liked" | "recentlyAdded" | "recentlyPlayed" | "missing" | "installed" }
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
  /** How many there are from each music service, and from "files". */
  services: Record<string, number>;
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
  /** Songs of each music service, and of "files". */
  services: Record<string, number>;
}

/** What a profile file contains. */
export interface Profile {
  path: string;
  name: string;
  savedAt: number;
  songs: number;
  playlists: number;
  liked: number;
  size: number;
  /** Saved by Audify before another one was used. */
  automatic: boolean;
}

export type Panel = "sidebar" | "content" | "queue";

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
  /** Set while the current song is one that a service plays. */
  online: OnlinePlayback | null;
}

/** What the player of a service should be doing. */
export interface OnlinePlayback {
  /** Different each time a song is started. */
  token: number;
  service: string;
  serviceId: string;
  url: string;
  /** Goes up with every jump to another position. */
  jump: number;
  /** Goes up with everything the user asks for. Reports name the one they follow. */
  turn: number;
  /** Whether it can be heard. Players need a moment to load. */
  running: boolean;
}

export type OnlineReport =
  | { type: "playing" | "progress"; position: number; duration: number }
  | { type: "paused"; position: number }
  | { type: "ended" }
  | { type: "failed"; message: string; skip: boolean };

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

/** Something that was played a lot. */
export interface Top {
  name: string;
  /** The artist of a song or album. */
  by: string | null;
  artwork: string | null;
  plays: number;
  seconds: number;
  /** Songs only, while they are in the library. */
  trackId: number | null;
}

interface PlayedOn {
  date: string;
  title: string;
  artist: string;
  plays: number;
}

/** The look back on a year. Dates are local, such as "2026-12-25". */
export interface Recap {
  year: number;
  seconds: number;
  plays: number;
  songs: number;
  artists: number;
  days: number;
  topSongs: Top[];
  topArtists: Top[];
  topAlbums: Top[];
  topGenres: Top[];
  /** Seconds by month and by hour of the day. */
  months: number[];
  hours: number[];
  busiest: { date: string; seconds: number } | null;
  first: PlayedOn | null;
  /** The song played most often on a single day, if more than once. */
  repeated: PlayedOn | null;
  streak: { days: number; from: string; to: string } | null;
  /** Only known if there is an earlier year. */
  newArtists: number | null;
  /** The most played songs that are still in the library. */
  playlist: number[];
}

export type DiscordStatus = (
  | { state: "off" | "noApplication" | "waiting" | "connected" }
  | { state: "refused"; reason: string }
) & { builtIn: boolean };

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

  /** Pictures from the services songs were imported from. */
  onlineCovers: "ask" | "on" | "off";
  /** Shows the current song in the user's Discord profile. */
  discord: boolean;
  /** Stays above games there, which changes "Listening to" to "Competing in". */
  discordFirst: boolean;
  discordApp: string;

  sidebarOpen: boolean;
  /** Ids of the tabs from top to bottom. Empty means the usual order. */
  sidebarOrder: string[];
  hiddenSidebar: string[];
  hiddenHome: string[];
  /** From left to right. */
  panelOrder: Panel[];
  /** The panel that has the players of the services at its bottom. */
  playerPlace: Panel;
  /** Sizes in pixels. 0 means the usual size. */
  sidebarWidth: number;
  queueWidth: number;
  playerHeight: number;
  /** The music service picked in each place. */
  serviceTabs: Record<string, string>;
  compactPlayer: boolean;
  /** The last year whose look back was opened by itself. */
  wrappedSeen: number;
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
  equaliser: boolean;
  /** In decibels, from the lowest to the highest frequency. */
  equaliserBands: number[];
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
  /** Add the songs to Liked Songs. */
  like: boolean;
  /** Import without a review. */
  auto: boolean;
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
  progress: ImportSteps | null;
}

/** How far the current step of an import is. */
export interface ImportSteps {
  done: number;
  total: number;
}

export type Service = "spotify" | "soundcloud" | "youtube";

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

/** A playlist or likes that did not come from a connected account. */
export interface SongList {
  service: Service;
  kind: "playlist" | "liked";
  /** Empty when only links were copied. */
  id: string;
  name: string;
  url: string | null;
  songs: {
    url: string;
    title: string | null;
    artist: string | null;
    album: string | null;
    duration?: number | null;
    artworkUrl?: string | null;
  }[];
}

/** A playlist or likes that anyone may see, which the service's player lists. */
export interface OpenList {
  service: Service;
  kind: "playlist" | "liked";
  id: string;
  name: string;
  url: string;
  source: string;
}

export interface Copied {
  list: SongList | null;
  /** What to do when the copied page cannot be used. */
  hint: string | null;
}

export type MusicPlayer = "mediaPlayer" | "itunes" | "other";

/** What another player keeps on this PC. */
export interface PlayerList {
  id: string;
  kind: "songs" | "liked" | "playlist";
  name: string;
  count: number;
  missing: number;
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
  /** The user's own copy. */
  trackId: number | null;
  /** The song in the library that the service plays, until there is a copy. */
  entryId: number | null;
  addedAt: number;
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
  repository: string;
  artworkDir: string;
}
