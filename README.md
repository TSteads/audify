<p align="center"><img src="assets/icon.svg" width="96" alt=""></p>
<h1 align="center">Audify</h1>
<p align="center">A local-first music player for Windows. Your files, your playlists, no account needed.</p>

![Home](docs/screenshots/home.png)

## Features

**Playing**
- MP3, FLAC, WAV, OGG Vorbis, M4A (AAC and ALAC), AIFF, CAF and MP2
- Gapless playback, optional crossfade, waveform seek bar, choice of output device
- Queue you can rearrange, shuffle, repeat, history and play counts
- Media keys, the Windows media overlay, a mini player, tray icon and global shortcuts

**Organising**
- Playlists inside folders inside folders, all by drag and drop
- Songs, albums, artists, genres, likes, recently played and recently added
- Instant search that ignores accents, filters and sorting; tested with 10,000 songs
- Editing of details and artwork, for one song or many
- Watched folders, and files that were moved are found again

**Importing**
- Files, folders, or a search of the places you choose on your PC
- Links to audio files and archive.org items, which are downloaded
- Links to YouTube, YouTube Music, SoundCloud and Spotify, which are matched with songs you own
- Playlists, likes and followed artists from your Spotify and SoundCloud accounts, in their order
- A review before anything is added, with duplicates, matches and problems marked

**Looks**
- Dark and light mode, twelve colour schemes, and a colour wheel for every part of the app
- Choose what Home and the sidebar show, compact or comfortable lists, text size

## Screenshots

| | |
|---|---|
| ![Playlist](docs/screenshots/playlist.png) | ![Album with the queue open](docs/screenshots/album.png) |
| ![Import](docs/screenshots/import.png) | ![Reviewing an import](docs/screenshots/review.png) |
| ![Colours](docs/screenshots/colours.png) | ![Light mode](docs/screenshots/light.png) |

## Installation

Download `Audify_x.y.z_x64-setup.exe` from the Releases page of this repository and run it. It
installs for your user only, so it needs no administrator rights, and adds Audify to the Start menu
and the desktop. Windows 10 (1809 or later) and Windows 11 are supported.

The installer is not signed, so SmartScreen may show a warning. Choose “More info”, then
“Run anyway”, or build Audify yourself as described below.

### Where things are kept

| What | Where |
|---|---|
| Library, settings and artwork | `%APPDATA%\app.audify.desktop` |
| Copies of imported songs | `Audify` in your Music folder; change it in Settings > Library |

Set the environment variable `AUDIFY_DATA_DIR` to keep the first group somewhere else.

**Audify never deletes your original files.** It works on its own copies, or only remembers where a
file is. Edited details are written to those copies only, unless you choose “All files, also my
originals” in the settings. Removing a song deletes a copy only when you tick the box for that, and
the copy goes to the Recycle Bin.

## Online sources: what is and is not possible

| Source | Details and artwork | Audio |
|---|---|---|
| Direct link to an audio file | Yes | Downloaded, after you confirm you may |
| archive.org | Yes | Downloaded where the archive allows it |
| YouTube, YouTube Music | Yes | No. YouTube’s terms do not allow it |
| Spotify | Yes | No. Spotify offers no audio files |
| SoundCloud | Yes | No. SoundCloud’s API terms do not allow apps to save audio. When a creator offers a download, Audify opens the track’s page |

Songs without audio are saved as links and marked “Not on this PC”. When you later add a matching
file, it takes its place in the playlist.

### Connecting Spotify

1. Open the [Spotify dashboard](https://developer.spotify.com/dashboard) and create an app. Spotify
   requires the owner of the app to have Premium.
2. Enter `http://127.0.0.1:43821/callback` as the redirect URI and tick “Web API”.
3. Copy the client ID to Audify: Import Music > Connect Spotify.

### Connecting SoundCloud

1. Register an app on [SoundCloud’s apps page](https://soundcloud.com/you/apps). SoundCloud requires
   an Artist Pro subscription for this.
2. Enter `http://127.0.0.1:43821/callback` as the redirect URI.
3. Copy the client ID and secret to Audify: Import Music > Connect SoundCloud.

You sign in on the service’s own page, in your browser. Audify never sees your password, asks for
reading access only, and stores the sign-in encrypted by Windows for your user account.
Disconnecting deletes it, together with the links and lists that came from the account.

## Privacy

There is no tracking and no Audify server. Audify goes online only for links you paste, accounts you
connect, the covers of songs saved as links, and the update check you start in Settings > About.

## Development

You need Windows with:

- [Node.js](https://nodejs.org) 22 or later
- [Rust](https://rustup.rs) 1.90 or later (stable, MSVC)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with
  “Desktop development with C++”
- WebView2, which is part of Windows 11 and current Windows 10

```powershell
npm install
npm run tauri dev      # run with live reload
npm run check          # check types
npm test               # interface tests
cargo test --lib --manifest-path src-tauri/Cargo.toml
```

### Building the installer

```powershell
npm run tauri build
```

The app is written to `src-tauri/target/release/audify.exe`, and the installer to
`src-tauri/target/release/bundle/nsis/`.

### Releasing

Change the version in `package.json` and `src-tauri/Cargo.toml`, then push a tag with the same
version, such as `v0.2.0`. GitHub Actions builds the installer and drafts a release with it.

### How it is made

| Part | Made with |
|---|---|
| Shell | [Tauri 2](https://tauri.app) |
| Interface (`src/`) | React, TypeScript, plain CSS, Zustand, TanStack Virtual, Lucide icons |
| Audio (`src-tauri/src/audio`) | Symphonia for decoding, cpal for output |
| Library (`src-tauri/src/db`, `library`) | SQLite, Lofty for tags |
| Imports (`src-tauri/src/imports`, `online`) | ureq, OAuth with PKCE, Windows data protection |

[DEVELOPMENT_NOTES.md](DEVELOPMENT_NOTES.md) explains how the parts work together.
After changing dependencies, run `npm run licences` to update the list shown in Settings > About.

Optional build settings are described in [.env.example](.env.example).

## Known limits

- Opus files cannot be played yet.
- YouTube playlists cannot be read; paste the links of the videos instead.
- Only Windows is built and tested.

## Licence

[MIT](LICENSE). Audify is not affiliated with Spotify, SoundCloud, YouTube or the Internet Archive.
