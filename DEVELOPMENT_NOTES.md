# Development notes

How Audify works inside, why it is that way, and what to watch out for. Read this and the newest
part of [UPDATE_LOG.md](UPDATE_LOG.md) before changing something, and keep both up to date.

## Overview

Tauri 2 app. Rust owns everything that must keep going when no window is open: audio, queue,
library, imports. The interface (React) shows state and sends commands. It holds no truth of its own.

```
src/                     interface
  lib/                   api.ts (every command), types.ts (mirrors the Rust types), colour, format, shortcuts
  state/                 zustand stores: library, player, settings, nav, ui, drag, importing, imports
  components/  pages/    pages/import = import pages, pages/settings = settings tabs
  styles/                base (tokens, controls), shell, pages, import, overlays
src-tauri/src/
  lib.rs                 start-up; connects the parts through notices
  commands.rs            the only entry points from the interface
  audio/                 plays files, knows nothing else
  player/                queue + library + audio; the single source of playback state
  library/               reading tags, copying, duplicates, queries, edits
  jobs.rs                one background thread for imports and rescans
  imports/               reviewed imports from any source
  online/                web requests, links, accounts
  integrations/          media keys, tray, notifications, windows, global shortcuts
  db/                    SQLite connection and migrations
```

### Events from Rust

| Event | Payload | Sent when |
|---|---|---|
| `player` | whole playback state | anything about playback changes |
| `library` | which kinds of data changed | `useQuery` reloads matching queries |
| `settings` | all settings | saved |
| `import-progress`, `import-finished` | progress, summary | quick imports (drag and drop) and rescans |
| `import` | `{ batch, items }`, changed items only | a reviewed import moves on |
| `accounts` | all accounts | connecting, connected, expired, disconnected |
| `songs-found` | number | saved online songs were matched with new files |
| `problem`, `action` | text | errors to show; tray and shortcut actions |

### Data

`library.db`, `artwork/` and the WebView data live in `%APPDATA%\app.audify.desktop`, or in
`AUDIFY_DATA_DIR`. Copied songs go to `<Music>\Audify` unless changed in the settings.
Migrations are in `db/migrations.rs`: **never edit one that was released, add a new one.**

- There is one SQLite connection behind a mutex. Never hold the lock while reading files or the web.
- **Locking trap:** in `if let … = f(&db.lock()) { … }` and `match f(&db.lock()) { … }` the lock is
  held until the end of the block. Locking again inside hangs the app. Put the result into its own
  `let` first. This has happened once, see the update log.
- `import::COMMIT` makes sure two imports cannot add the same file at once.

## Safety rules for files

- Originals are never moved or deleted. Tags are only written to copies Audify made (`managed = 1`),
  unless the user set `writeTags` to `all`.
- Copies are created with `create_new`, so nothing is overwritten.
- Copies are deleted only when the user ticks the box, and then go to the Recycle Bin.

## Importing

There are two ways in:

1. **Quick**: files dropped on the window (`import_paths`, `state/importing.ts`). A small dialog,
   unless a default was chosen in the settings, then straight to `library/import.rs`. The result is
   recorded as a finished import, which “Details” opens.
2. **Reviewed**: everything on the Import page (`imports/mod.rs`, `state/imports.ts`,
   `pages/import/Batch.tsx`). States: `reading` → `review` → `running` → `done`.

Both use `import::commit`, which decides between new, duplicate, moved and copied.

- Reading links and lists, downloads, and file work each have their own thread, so a slow website
  does not hold up files.
- Item statuses: `ready`, `working`, `added`, `matched` (an online song you own), `linked` (saved as
  a link), `duplicate`, `failed`. An import that was cut off goes back to `review` at the next start.
- `matchLevel`: `exists` (same file), `good`, `check` (the user has to confirm it), `chosen`.
  Unconfirmed `check` matches are saved as links, never treated as owned. Confirmed ones are
  remembered per online song.
- A download whose song is already in the library is skipped while “Skip duplicates” is on.
- **Order in playlists:** `playlist_tracks.source_index` is the place in the original list.
  Songs without a file are rows in `playlist_gaps`. When a matching file is added (`match_saved`), or
  the user points at one, the song goes to that place. `playlists.origin` identifies the source, so
  importing a list again updates the same playlist.
- Scanning only searches places the user ticks. `places.rs` refuses AppData, ProgramData, Program
  Files, Windows and hidden folders. Keep it that way: other apps keep protected audio there.

## Online services

Rules as published in December 2026. Check them again before changing anything here.

| Service | What Audify does | Why |
|---|---|---|
| Spotify | OAuth with PKCE, no secret. Reads playlists, liked songs, followed artists | There is no audio in the API |
| SoundCloud | OAuth with PKCE and secret. Reads playlists and likes; opens the track page for downloads | API terms, section 5: apps may not offer saving audio, whatever the uploader allows |
| YouTube | oEmbed: title, channel, picture | Terms forbid downloading; playlists would need an API key |
| archive.org | Metadata API and download addresses | Restricted items stay links |

- Never add audio downloads for the first three.
- The redirect address is `http://127.0.0.1:43821/callback` (`oauth::PORT`). Users register exactly
  this one, so do not change it. SoundCloud allows no other port; Spotify falls back to any free one.
- Spotify needs `127.0.0.1`, not `localhost`. New Spotify apps need an owner with Premium and allow
  only a few other users, which is why everybody enters their own client ID.
  `AUDIFY_SPOTIFY_CLIENT_ID` can build one in.
- Tokens and the secret are encrypted with Windows DPAPI (`secrets.rs`) and never sent to the
  interface.
- Spotify playlists use `/playlists/{id}/items`, entries `item`; the older `track` is still read.
- Requests honour `Retry-After`. A 401 renews the sign-in once, then asks to connect again.
- Disconnecting deletes everything that came from the service (their terms ask for it). Spotify has
  no address for revoking access, so the user is pointed to their account page.
- Covers of online songs are shown from the service's own address and not stored. New hosts must be
  added to `img-src` in `tauri.conf.json`.

### Testing without accounts

Debug builds read `AUDIFY_TEST_SERVER=http://127.0.0.1:9444` and send each request for
`https://host/path` to `<server>/host/path`. A small server that answers like the real services is
enough to test signing in, paging, rate limits and expiry. Release builds ignore it.

## Appearance

- Colours are CSS variables in `styles/base.css`. The same values are in `lib/colour.ts` as
  `DEFAULTS`; **change both together.**
- `darkColours` and `lightColours` in the settings hold only what the user changed, by role.
  `paletteStyles` derives hover, lines and menus from the seven roles. The accent is shared.
- `data-theme` follows how bright the main area really is, so shadows stay right with odd colours.
- `colour.test.ts` checks that text is readable in every built-in scheme.
- Messages (`.toasts`) sit below menus, so they cannot swallow clicks.
- Page layouts adapt with container queries, because the queue panel changes the available width.

## Building

`npx tauri build --no-bundle --debug` is the quickest way to a runnable app. Debug builds open
a console window; never pin or share `target/debug/audify.exe`.
`npm run tauri build` makes the installer. The licence list in `public/licences.json` comes from
`npm run licences`.

The installer writes to `%LOCALAPPDATA%\Audify` and adds the Start menu and desktop icons. `/P` installs
without questions. The library is in a different folder, which the installer does not touch.

Versions are in `package.json` and `Cargo.toml`. The release workflow refuses a tag that does not
match `package.json`.

## Limits and what is not tested

- **Real Spotify and SoundCloud accounts have not been tested**, only a stand-in server built from
  the documentation. SoundCloud's documentation does not say whether it accepts a `127.0.0.1`
  redirect address.
- Not tested by hand: the Windows file pickers, dropping files from Explorer, the look of
  notifications, tray menu clicks, minimising to the tray, starting with Windows, switching the
  output device while playing, the update check, and playing on launch.
- The GitHub workflows have not run yet, as there is no repository.
- Opus is not supported by the decoder.
- Deleting a song does not reopen its gap in an imported playlist.
- The installer is not signed.
