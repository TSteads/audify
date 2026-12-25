<p align="center"><img src="assets/icon.svg" width="96" alt=""></p>
<h1 align="center">Audify</h1>
<p align="center">A local-first music player for Windows. Your files, your playlists, no account needed.</p>

<p align="center"><b><a href="https://github.com/TSteads/audify/releases/latest">Download for Windows</a></b> · <a href="#installation">Install guide</a> · <a href="#shortcuts">Shortcuts</a></p>

![Home](docs/screenshots/home.png)

## Features

**Playing**
- MP3, FLAC, WAV, OGG Vorbis, M4A (AAC and ALAC), AIFF, CAF and MP2
- Gapless playback, optional crossfade, waveform seek bar, choice of output device
- A ten-band equaliser with presets, for your own music files
- Queue you can rearrange, shuffle, repeat, history and play counts
- Media keys, the Windows media overlay, a mini player and a tray icon
- Spotify’s shortcuts inside Audify, and separate ones for when you type or play a game in another window
- Discord can show what you listen to, if you switch it on
- Songs from SoundCloud, YouTube and Spotify, in the official player of each service (Spotify usually
  only gives other apps a preview)
- **Wrapped:** your listening time, top songs, artists and albums of the year, counted on your PC.
  It opens in December, and Settings > Wrapped shows it any time

**Organising**
- Playlists inside folders inside folders, all by drag and drop
- Songs, albums, artists, genres, likes, recently played and recently added
- Tabs for Spotify, SoundCloud, YouTube and your own files, over songs, albums, artists, likes and playlists
- Songs by several people show each artist by themselves. Every artist has a page with their songs, how often
  you played them, and the most popular first
- “Installed” holds every music file on the PC, whether imported or downloaded
- Instant search that ignores accents, filters and sorting; tested with 10,000 songs
- Editing of details and artwork, for one song or many
- Watched folders, and files that were moved are found again

**Importing**
- Files, folders, or a search of the places you choose on your PC
- Links to audio files and archive.org items, which are downloaded
- Links to public playlists of YouTube and SoundCloud, and all public likes of a SoundCloud profile,
  without an account or key
- All releases of NoCopyrightSounds as a playlist, with one click
- **Import via browser:** sign in to Spotify, SoundCloud or YouTube in your own browser, come back, tick
  playlists and likes, or import everything at once. Without a key, copy a playlist page with Ctrl+A and Ctrl+C instead
- **Import via app:** playlists, loved songs and files of Media Player, iTunes, and other players that
  can save playlist files; playlists and likes of the Spotify app
- Playlists keep their name and order. Likes go to Liked Songs, and also become a playlist such as
  “Liked Songs (Spotify)”. Songs you have as files play from
  the PC, others in the player of their service
- Upload media: copy links in an app or website, and they are filled in when you come back
- A review for files, folders and links, with duplicates, matches and problems marked

**Looks**
- Dark and light mode, twelve colour schemes, and a colour wheel for every part of the app
- Choose what Home and the sidebar show, compact or comfortable lists, text size
- Drag the edges of the sidebar, queue and online player to resize them, and drag the panels to move them
- Drag the tabs in the sidebar into your own order, or hide them with the button beside the logo
- **Profiles:** save everything you set up, go back to it later, or export it to a file for another PC

**Private and accessible**
- No tracking, advertising or account, and one button that deletes everything Audify stored
- Works with the keyboard and screen readers, and text is readable in dark and light mode

## Screenshots

| | |
|---|---|
| ![Playlist](docs/screenshots/playlist.png) | ![Album with the queue open](docs/screenshots/album.png) |
| ![Import](docs/screenshots/import.png) | ![An imported playlist](docs/screenshots/review.png) |
| ![Colours](docs/screenshots/colours.png) | ![Light mode](docs/screenshots/light.png) |
| ![Wrapped](docs/screenshots/wrapped.png) | |

## Installation

You need Windows 11, or Windows 10 (1809 or later), 64-bit.

1. Open the [newest release](https://github.com/TSteads/audify/releases/latest). Under **Assets**, download
   the file that ends in `_x64-setup.exe`.
2. If the browser holds the file back because it is rarely downloaded, choose to keep it.
3. Open the file. The installer is not signed, so Windows may say “Windows protected your PC”. Choose
   **More info**, then **Run anyway**. You can compare the file with `SHA256SUMS.txt` first, see below.
4. Follow the installer. It installs for your user only and needs no administrator rights.
5. Start Audify from the desktop or the Start menu, and choose **Import music**.

**Updating:** close Audify, then install the newer version the same way. Your library, playlists and settings
stay. Settings > About tells you whether there is a newer version.

**Moving to another PC:** export a profile in Settings > Profiles, install Audify on the other PC, and import the
file there. Music files and sign-ins are not part of it, so copy your music too and connect accounts again.

**Removing:** Windows Settings > Apps > Installed apps > Audify > Uninstall. To delete your library as well,
first choose “Delete my Audify data” in Settings > Privacy. Your music files stay.

<details>
<summary>Checking the download</summary>

In PowerShell, in the folder of the download:

```powershell
Get-FileHash .\Audify_*_x64-setup.exe
```

The result has to be the same as in `SHA256SUMS.txt` of the release.
</details>

### Where things are kept

| What | Where |
|---|---|
| Library, settings and artwork | `%APPDATA%\app.audify.desktop` |
| Saved profiles | `%APPDATA%\app.audify.desktop\profiles` |
| Copies of imported songs | `Audify` in your Music folder; change it in Settings > Library |

Set the environment variable `AUDIFY_DATA_DIR` to keep everything in a folder of your choice.

**Audify never deletes your original files.** It works on its own copies, or only remembers where a
file is. Edited details are written to those copies only, unless you choose “All files, also my
originals” in the settings. Removing a song deletes a copy only when you tick the box for that, and
the copy goes to the Recycle Bin.

## Shortcuts

In Audify they are the same as in Spotify. Change them in Settings > Keyboard, or press Ctrl + / to see them.

| Action | In Audify | In other windows |
|---|---|---|
| Play or pause | Space | Ctrl + Alt + Shift + Space |
| Next, previous song | Ctrl + →, ← | Ctrl + Alt + Shift + →, ← |
| Volume up, down | Ctrl + ↑, ↓ | Ctrl + Alt + Shift + ↑, ↓ |
| Mute | M | Ctrl + Alt + Shift + M |
| Like | Alt + Shift + B | Ctrl + Alt + Shift + B |
| Forward, back 5 seconds | Shift + →, ← | |
| Shuffle, repeat | Ctrl + S, Ctrl + R | |
| Search, filter this page | Ctrl + K, Ctrl + F | |
| Home, library, playlists | Alt + Shift + H, 0, 1 | |
| Artists, albums, Liked Songs | Alt + Shift + 3, 4, S | |
| Song that is playing, queue, tabs | Alt + Shift + J, Q, L | |
| Mini player, settings | Alt + Shift + M, Ctrl + , | |

In other windows only the longer combinations work, so typing and games never control Audify by accident.
Media keys always work.

## Online sources: what is and is not possible

| Source | Details and artwork | Audio |
|---|---|---|
| Direct link to an audio file | Yes | Downloaded, after you confirm you may |
| archive.org | Yes | Downloaded where the archive allows it |
| YouTube, YouTube Music | Yes, also playlists and liked music | Plays in YouTube’s player, no file. YouTube’s terms do not allow downloads |
| Spotify | Yes | Plays in Spotify’s player, usually a preview, no file. Spotify offers no audio files |
| SoundCloud | Yes | Plays in SoundCloud’s player, no file. SoundCloud’s API terms do not allow apps to save audio. When a creator offers a download, Audify opens the track’s page |

Songs without a file carry the name of their service and need the internet. When you later add a
matching file, it takes their place in playlists and in Liked Songs.

The services want their players to be visible, so one shows below the sidebar while it plays. YouTube
also pauses while Audify is minimised or hidden.

Songs downloaded inside the Spotify, SoundCloud or YouTube apps are locked to those apps, so no other
player can use them. Audify does not try to.

### Connecting Spotify

1. Open the [Spotify dashboard](https://developer.spotify.com/dashboard) and create an app. Spotify
   requires the owner of the app to have Premium.
2. Enter `http://127.0.0.1:43821/callback` as the redirect URI and tick “Web API”.
3. Copy the client ID to Audify: Import via browser > Spotify.

### Connecting SoundCloud

1. Register an app on [SoundCloud’s apps page](https://soundcloud.com/you/apps). SoundCloud requires
   an Artist Pro subscription for this.
2. Enter `http://127.0.0.1:43821/callback` as the redirect URI.
3. Copy the client ID and secret to Audify: Import via browser > SoundCloud.

### Connecting YouTube

1. In the [Google Cloud console](https://console.cloud.google.com/apis/credentials), create a project
   and switch on the YouTube Data API v3. This is free.
2. Set up the consent screen, and add your own Google account as a test user.
3. Create an OAuth client ID of the type “Desktop app”.
4. Copy the client ID and secret to Audify: Import via browser > YouTube.

While the project is in testing, Google ends the sign-in after about a week. Connect again when
Audify asks for it.

You sign in on the service’s own page, in your browser. Audify never sees your password, asks for
reading access only, and stores the sign-in encrypted by Windows for your user account.
Disconnecting deletes it, together with the links and lists that came from the account.

### Connecting Discord

1. On [Discord’s developer page](https://discord.com/developers/applications), create an application named
   Audify. Discord shows this name in your profile. Its icon appears for songs without a cover.
2. Copy its Application ID to Audify: Settings > Interface > Discord.

Discord puts games above music. “Stay above games” on the same page changes that, but Discord then writes
“Competing in Audify” instead of “Listening to Audify”.

## Privacy

There is no tracking and no Audify server. Audify goes online only for links you paste, accounts you
connect, covers and Discord if you allow them, and the update check you start in
Settings > About. Settings > Privacy shows what is stored and deletes it.

Read the [privacy policy](PRIVACY.md) and the [terms of use](TERMS.md).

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
version, such as `v0.2.0`. GitHub Actions builds the installer and publishes a release with it.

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
- By its link, Audify can read the first 200 songs of a YouTube playlist, and only public or unlisted
  ones. With your own key there is no such limit, and Liked videos work too.
- Spotify playlists need your own key, copying in the Spotify app, or Spotify’s data export.
- The equaliser does not change songs from Spotify, SoundCloud and YouTube, as they play in the services’ own
  players.
- Only Windows is built and tested.

## Licence

[MIT](LICENSE). Audify is not affiliated with Spotify, SoundCloud, YouTube or the Internet Archive.
