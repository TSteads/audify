# Development notes

How Audify works inside, why it is that way, and what to watch out for. Read this and the newest
part of [UPDATE_LOG.md](UPDATE_LOG.md) before changing something, and keep both up to date.

## Overview

Tauri 2 app. Rust owns everything that must keep going when no window is open: audio, queue,
library, imports. The interface (React) shows state and sends commands. It holds no truth of its own.

```
src/                     interface
  lib/                   api.ts (every command), types.ts (mirrors the Rust types), colour, format, shortcuts
  state/                 zustand stores: library, player, settings, nav, ui, drag, importing, imports,
                         online (playlists read from links), wrapped
  components/  pages/    pages/import = import pages, pages/settings = settings tabs
  styles/                base (tokens, controls), shell, pages, import, overlays, wrapped
src-tauri/src/
  lib.rs                 start-up; connects the parts through notices
  commands.rs            the only entry points from the interface
  audio/                 plays files, knows nothing else
  player/                queue + library + audio; the single source of playback state
  profiles.rs            saving, exporting and importing everything as one file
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
| `discord` | nothing | the connection to Discord changed; ask `discord_status` |
| `problem`, `action` | text | errors to show; tray and shortcut actions |

### Data

`library.db` and `artwork/` live in `%APPDATA%\app.audify.desktop`, the log and the WebView data in
`%LOCALAPPDATA%\app.audify.desktop`. `AUDIFY_DATA_DIR` moves all of it, so tests never touch the real data. Such a copy runs beside the installed Audify and leaves starting with Windows alone. Copied songs go to `<Music>\Audify` unless changed in the settings.
Migrations are in `db/migrations.rs`: **never edit one that was released, add a new one.**

- There is one SQLite connection behind a mutex. Never hold the lock while reading files or the web.
- **Locking trap:** in `if let … = f(&db.lock()) { … }` and `match f(&db.lock()) { … }` the lock is
  held until the end of the block. Locking again inside hangs the app. Put the result into its own
  `let` first. This has happened once, see the update log.
- `import::COMMIT` makes sure two imports cannot add the same file at once.

### Artists of songs that several people made

- `tracks.artist_id` still points to the artist text as it came, such as "Rival x Cadmium". Who that is one by
  one is in `credits` (and `album_credits`), with the guests from titles ("feat. …", `role` 1) and artists that
  only the album names (`role` 2). Artist pages, counts and Wrapped use these. `Track.artists` has them for the
  interface, shown by `components/ArtistLinks.tsx`.
- `library/credits.rs` works it out. Commas, "feat.", "x" and the like always separate. "&", "and", "+" and
  "with" only do if one of the two is also named without the other, or if the pair has just one song. So "T & Sugah"
  stays, and "Tobu & Itro" is split. The rest of the library therefore matters: **always rebuild as a whole.**
- Triggers put a row into `credits_stale` when songs change, and `credits::ensure` rebuilds before the next query.
  New queries that use credits must call it first. 2,700 songs take well under a tenth of a second.
- `artist_rules` has what the user corrected ("… is one artist" in the song menu, "Show as separate artists"
  on the artist page).

### Listening history and Wrapped

- `plays` has a row for every play, with the seconds listened and a copy of the song's name, artist, album,
  genre and cover, so removing a song does not change the past. A song counts as played after 10 seconds
  or half its length (`PLAYED_AFTER`), and the time is written every 5 seconds and when the song changes.
- Plays from before migration 5 have only the 10 seconds that made them a play.
- `library/recap.rs` works out a year. Years, days and hours are local time. Songs are grouped by folded
  title and artist, not by id, because a file may replace an online song.
- `state/wrapped.ts`: `wrappedYear` says which year is out (December, and January for the year before),
  `announceWrapped` opens it once (`wrappedSeen` in the settings) when Home is shown and at least
  `ENOUGH_SONGS` songs were played. Hiding “wrapped” on Home also stops it from opening.

## Safety rules for files

- Originals are never moved or deleted. Tags are only written to copies Audify made (`managed = 1`),
  unless the user set `writeTags` to `all`.
- Copies are created with `create_new`, so nothing is overwritten.
- Copies are deleted only when the user ticks the box, and then go to the Recycle Bin.

## Privacy and deleting data

- `PRIVACY.md` and `TERMS.md` are the single source: Settings > Privacy shows the same files through
  `components/Document.tsx`, which knows only the Markdown they use. **Whenever Audify stores or sends
  something new, change `PRIVACY.md` and its date in the same commit.**
- `onlineCovers` is `ask`, `on` or `off`. Pictures from the services load only when it is `on`
  (`Cover` in `pages/import/parts.tsx`). `CoverNotice` asks once, with two equal buttons.
- Signing in needs two ticks that start empty, kept in `state/consent.ts` (localStorage).
- `delete_data` disconnects accounts, turns off autostart, clears the WebView, leaves the file
  `delete-everything` in the data folder and restarts. `erase_if_asked` in `lib.rs` deletes the
  library before it is opened, because open files cannot be deleted. Music files are never touched,
  except Audify's own copies when the box is ticked (Recycle Bin).
- The texts are written for this project and are not legal advice.
- The project address `TSteads/audify` is the default in `app_info`; builds by GitHub Actions use the
  repository they run in.

## Importing

There are two ways in:

1. **Quick**: files dropped on the window (`import_paths`, `state/importing.ts`). A small dialog,
   unless a default was chosen in the settings, then straight to `library/import.rs`. The result is
   recorded as a finished import, which “Details” opens.
2. **Reviewed**: everything on the Import page (`imports/mod.rs`, `state/imports.ts`,
   `pages/import/Batch.tsx`). States: `reading` → `review` → `running` → `done`.

Both use `import::commit`, which decides between new, duplicate, moved and copied.

- **Upload media** (`pages/import/Upload.tsx`) is the link field with steps for each service. Every tab
  accepts every kind of link. After “Open app” or “Open website”, links copied there are added when the
  window gets the focus back. `integrations/apps.rs` reads the clipboard and only ever hands music links
  to the interface, never other text. “Open app” shows when the PC has an app for `spotify:` or
  `soundcloud:` addresses.
- **Import via browser and via app** (`From.tsx`, `Service.tsx`, `Copying.tsx`, `Player.tsx`, `Picker.tsx`)
  start without a review (`Options::auto`). Lists become playlists, likes go to Liked Songs
  (`Options::like`), and doubtful matches are saved as links that the import's details offer to confirm.
- `like_imported` counts the time down by position, so Liked Songs keeps the order of the service.
- **Copied pages:** `lists::from_page` reads the HTML that a browser puts on the clipboard, together
  with the address of the page. It depends on how the links of SoundCloud and YouTube look and must be
  checked when they change. Spotify's app copies plain links instead, looked up one by one.
- `imports/players.rs` reads folders, playlist files (M3U, PLS, WPL, ZPL, XSPF, ASX) and the iTunes
  library file. Songs marked as protected count as not available.
- Reading links and lists, downloads, and file work each have their own thread, so a slow website
  does not hold up files.
- Item statuses: `ready`, `working`, `added`, `matched` (an online song you own), `linked` (saved as
  a link), `duplicate`, `failed`. An import that was cut off goes back to `review` at the next start.
- `matchLevel`: `exists` (same file), `good`, `check` (the user has to confirm it), `chosen`.
  Unconfirmed `check` matches are saved as links, never treated as owned. Confirmed ones are
  remembered per online song.
- A download whose song is already in the library is skipped while “Skip duplicates” is on.
- **Order in playlists:** `playlist_tracks.source_index` is the place in the original list.
  Songs without a file are tracks too, see “Playing online songs”. When a matching file is added
  (`match_saved`), or the user points at one, `link_song` puts it in their place. `playlists.origin` identifies the source, so
  importing a list again updates the same playlist.
- Scanning only searches places the user ticks. `places.rs` refuses AppData, ProgramData, Program
  Files, Windows and hidden folders. Keep it that way: other apps keep protected audio there.

## Playing online songs

- An online song is a row in `tracks` with `online_id` set and `path` = `online:<id>`. It has no file, so
  code that touches files must skip it. `TrackSource::Installed` is everything without `online_id`.
- `Player` stays the only source of truth. For an online song it publishes `online` in its state;
  `components/OnlinePlayer.tsx` passes that to the player page, whose reports come back through
  `online_report(token, turn, report)`. `token` is the song, `turn` grows with each play and pause, so late
  reports cannot undo what the user just did.
- `online/player_page.html` holds the official embedded players. `player_page.rs` serves it as
  `https://app.audify.desktop` through WebView2's virtual hosts. **Do not serve it from 127.0.0.1**
  (YouTube refuses almost all music there, error 150) **or from a Tauri protocol** (the page could then
  call commands). Its policy allows "unsafe-eval" because Spotify's script needs it.
- Importing a list again keeps what is there. Only songs still called “Unknown artist”, and not edited by hand,
  get their details from the new import (`imports::store::entry`).
- YouTube's rules: at least 200 × 200, visible, not covered, no playing in the background. A page is not
  told when WebView2's window is minimised, so `OnlinePlayer` asks the window every second.
- Playlists by link: the same page lists them. YouTube gives at most 200 entries. SoundCloud: a set, or
  `users/<id>` for someone's own tracks and `users/<id>/favorites` for their likes. The widget loads about
  30 songs a second and never says how many there are for a user.
- Spotify's player usually plays 30 seconds, and ends without a pause event. It has no volume either, so
  `integrations/loudness.rs` sets the volume of the browser's sound in Windows instead. Windows remembers that per
  program, which is why it is set back to full for the other services and when Audify closes.
- The same thread names that sound "Audify" and gives it Audify's icon, so the volume mixer does not
  show "msedgewebview2". EarTrumpet reads both only once, when the sound appears, so `NewSounds` is told by Windows
  about new sounds and labels them at once. The icon must be the plain path of the exe: **with ",0" behind it, as
  Windows documents it, EarTrumpet shows no icon.**

## Sound, shuffle and repeat

- `audio/equaliser.rs` runs in the output callback, only for files. It turns everything down as far as the highest
  band goes up, so nothing clips. `preview_equaliser` is for dragging and does not save.
- Playing something passes `shuffle: true` or nothing. **Never pass `false`**: shuffle and repeat stay as they are
  until the user turns them off. Without a start index, shuffle picks a random first song.

## Discord

- `integrations/discord.rs` talks to the Discord app through its named pipe (`discord-ipc-0` to `9`): handshake with
  an application ID, then `SET_ACTIVITY`, at most every 4 seconds. Off by default. The ID comes from the settings
  or from `AUDIFY_DISCORD_APP_ID` when building.
- The icon of the application on Discord is `assets/discord-icon.svg` (the app icon on plain black), uploaded by hand
  as a 1024 px PNG: `npx tauri icon assets/discord-icon.svg -o <folder> --png 1024`.
- `discord_first` ("Stay above games", off by default) sends activity type 5 (competing) instead of 2 (listening).
  Discord always lists games above listening, and has no other way to change the order. The price is the text
  "Competing in Audify".
- Debug builds use the pipe in `AUDIFY_DISCORD_PIPE` instead, to test with a stand-in.

## Online services

Rules as published in December 2026. Check them again before changing anything here.

| Service | What Audify does | Why |
|---|---|---|
| Spotify | OAuth with PKCE, no secret. Reads playlists, liked songs, followed artists | There is no audio in the API |
| SoundCloud | OAuth with PKCE and secret. Reads playlists and likes; opens the track page for downloads | API terms, section 5: apps may not offer saving audio, whatever the uploader allows |
| YouTube | OAuth with PKCE and secret, `youtube.readonly`. Reads playlists and liked music; oEmbed for single links | Terms forbid downloading |
| archive.org | Metadata API and download addresses | Restricted items stay links |

- Never add audio downloads for the first three. They are played, in their own players only.
- YouTube's developer policies want stored API data renewed or deleted within 30 days. Audify does not
  renew by itself: importing a list again updates it, and disconnecting deletes the data. **Solve this
  before offering a built-in YouTube key.**
- Google ends sign-ins of projects in testing after about 7 days.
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
- Addresses the interface may open are listed in `capabilities/default.json`. Without an entry there,
  `openUrl` fails.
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
- The sidebar: `sidebarOrder` holds tab ids (empty = usual order; `inOrder` places tabs added in newer
  versions), `sidebarOpen` hides it. Tabs move by dragging, Alt+Up/Down or their menu. `--sidebar-width`
  and `--topbar-start` in `shell.css` set the widths.
- Everything in the top row is centred on one line (26 px). The window buttons fill its height.
- Checked with axe-core on every page in dark and light. `--faint` and `--accent-text` of light mode are
  as dark as they are to pass; keep them so.
- Page layouts adapt with container queries, because the queue panel changes the available width.

### Panels

- `lib/layout.ts` works out the columns from `panelOrder`, `playerPlace` and the sizes (0 = usual size), and shrinks
  them so that the page keeps its smallest width. The sizes in the settings stay as the user chose them.
- `components/Panels.tsx` has the grips, edges and drop marks. **The online player must not be moved in the DOM:** an
  iframe that changes its parent loads again and the song starts over. Panels move with CSS `order` and grid places only.
- Double-click or Enter on an edge brings the usual size back, arrow keys resize.

### Services

- `service` in the library queries is `spotify`, `soundcloud`, `youtube` or `files`. `ServiceTabs` shows only services that
  have songs, and nothing with fewer than two. A playlist belongs to the service it was imported from.
- Titles, artists and albums are sorted without leading punctuation (`by_name`).

## Shortcuts

- Each action has `app` (only while Audify is in front, handled by the page) and `global` (registered in Windows, works
  everywhere). `usableGlobally` and `settings.rs` refuse global ones that would swallow typing.
- `default_shortcuts` in `settings.rs` are Spotify's. New actions get their usual keys only if the user has not used
  them for something else.
- While a text field has the focus, only shortcuts that do nothing in text fields work.

## Profiles

- A `.audify` file is a SQLite copy of the library (`VACUUM INTO`) with the tables `profile` and `profile_covers`, and
  its own application ID. Accounts are deleted from it with `secure_delete`. **A new table with secrets must be
  emptied in `profiles::save` too.**
- A file from outside is not trusted: `trusted_schema` is off, `quick_check` runs, and its tables must be exactly those
  that Audify's own migrations make. Older versions are migrated, newer ones refused.
- Using a profile puts the new library beside the old one as `next-library.db`; `take_over` swaps them at the next
  start, before the library is opened. "Settings only" needs no restart.
- Sign-ins, the output device and a music folder that exists stay those of this PC.
- Before every change Audify saves "Before …" by itself and keeps the newest five of these.

## Building

`npx tauri build --no-bundle --debug` is the quickest way to a runnable app. Debug builds open
a console window; never pin or share `target/debug/audify.exe`.
`npm run tauri build` makes the installer. The licence list in `public/licences.json` comes from
`npm run licences`.

The installer writes to `%LOCALAPPDATA%\Audify` and adds the Start menu and desktop icons. `/P` installs
without questions. The library is in a different folder, which the installer does not touch.

Versions are in `package.json` and `Cargo.toml`. The release workflow refuses a tag that does not
match `package.json`, and publishes the release right away.

## Limits and what is not tested

- **Real signed-in Spotify, SoundCloud and YouTube accounts have not been tested**, only a stand-in server
  built from the documentation. Public playlists, likes and playing were tested with the real services. SoundCloud's documentation does not say whether it accepts a `127.0.0.1`
  redirect address.
- The shortcuts for other windows were checked to be registered in Windows (and plain keys not to be), but not pressed
  by hand in a game. Games with administrator rights or their own keyboard handling may not let them through.
- The file pickers of exporting and importing profiles were not clicked, only the commands behind them.
- A profile from a really different PC has not been tried, only one imported again on the same PC.
- Discord: tested with a stand-in and with the real app and a real application, which accepted the song. How it
  looks in a profile was not looked at.
- “Import everything” right after signing in was not tested with a real account.
- Not tested by hand: the Windows file pickers, dropping files from Explorer, the look of
  notifications, tray menu clicks, minimising to the tray, starting with Windows, switching the
  output device while playing, the update check, and playing on launch.
- Copied pages were tested with a page put on the clipboard by a script, in the form the websites had in
  December 2026, not with Ctrl+A and Ctrl+C in a real signed-in browser.
- The formats of Spotify's data export and of the iTunes library file are from memory and tested with
  files made for it, not with real ones.
- Copied links that are tried again go to the end of their playlist.
- Songs that a service blocks in a country or for other apps are skipped with a message.
- Songs imported before their length was known show none until they are played.
- “Open app” for Spotify was not clicked in a test, only its address was allowed.
- Opus is not supported by the decoder.
- The installer is not signed.
