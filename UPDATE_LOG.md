# Update log

Newest first. Details are in [DEVELOPMENT_NOTES.md](DEVELOPMENT_NOTES.md).

## 2026-12-25: 0.2.0 – Profiles, movable panels, Spotify's shortcuts

- Settings > Profiles: save everything in Audify, export it to a file, import it all or only its settings.
- Sidebar, queue and online player can be resized at their edges and dragged to another place.
- Tabs for Spotify, SoundCloud, YouTube and own files on songs, albums, artists, genres, likes and playlists, with
  sorting there and for playlists. Names are sorted without leading punctuation.
- The shortcuts are Spotify's. Other windows have their own, longer ones. Settings > Keyboard shows both.
- The volume mixer and EarTrumpet show Audify's icon and name from the first sound on.
- “Stay above games” for Discord (Settings > Interface), off at first.
- Tagging a version publishes a release with the installer.

Tested in the running app with a copy of a real library (18,303 songs, 66 playlists): resizing and moving while a
song went on, also at 860 × 560; all shortcuts groups and typing in fields; counts of every service tab; saving,
exporting (no sign-ins in the file), using settings only, and a full profile with restart; the icon in the real
EarTrumpet; axe-core on the new pages in dark and light. Not tested: pressing the shortcuts in a game, the
file pickers, a profile on another PC.

## 2026-12-25: Volume for Spotify, equaliser, single artists, Discord

- The volume bar works for Spotify too. The Windows volume mixer shows Audify with its icon, not msedgewebview2.
- Equaliser with ten bands and presets in Settings > Playback, for music files.
- Songs by several people list each artist, and each leads to a page with all their songs. The artist pages
  show plays and listening time and can sort by most popular.
- Discord can show the current song (Settings > Interface). It needs an application ID. Its icon there is
  `assets/discord-icon.svg`.
- After signing in to a service, all playlists and likes are imported at once, if wanted. “Import everything”
  does it again later.
- Likes from a service also become a playlist, “Liked Songs (Spotify)” and so on.
- Fixed: the play button of a playlist turned shuffle off. Shuffle and repeat now stay until turned off.
- The volume starts at 40% the first time, and is kept afterwards.
- Fixed: a song that came without its artist stayed “Unknown artist” when a later import knew the name.

Tested in the running app with a copy of a real library (2,692 songs): the measured loudness of all three
services and of a file at different volumes, muting, and the equaliser; shuffle and repeat over several playlists;
artist links and pages; sending songs to a stand-in for Discord and to the real app; likes from YouTube links as a playlist; closing the
window ends the app, also in the installed release; 65 real playlists and likes (18,300 songs) read from signed-in
browser pages and imported with `import_songs`, each compared with its source, and played from all three services; axe-core on the new screens in dark and light. Not tested: signed-in accounts, “Audify” with its icon seen in the volume mixer (only read out from Windows), and how
a song looks in a Discord profile.

## 2026-12-25: Online songs play, Wrapped, Installed

- Imported songs without a file are normal songs now. They play in the official player of SoundCloud,
  YouTube or Spotify, below the sidebar, with queue, seeking and media keys. Older saved links were
  turned into such songs.
- Public YouTube and SoundCloud playlists, and the likes of a SoundCloud profile, are imported from their
  link without a key. Every import shows its progress.
- “NCS music” on the import page: all releases of NoCopyrightSounds as a playlist (2,015 songs).
- Wrapped: opens once in December, sits at the top of Home until the end of January, and is always in
  Settings > Wrapped. Audify now stores how long each song was played.
- “Installed”: all music files on the PC, in the sidebar and as the first folder.
- The play button lies on the cover of a song. Like and “Add to a playlist” are beside play and pause.
- Titles like “Artist - Song [NCS Release]” are split into artist and song.

Tested in the running app: 182 likes and a playlist from SoundCloud, 91- and 200-song playlists from
YouTube, all of NCS, one Spotify song; play, pause, seek, next, previous and moving on across all three
services and files, also minimised (YouTube pauses then); a file taking the place of its online song in the
playlist and in Liked Songs; deleting everything; the look back with 2,800 made-up plays; upgrading a copy of a real
library with 99 likes; axe-core on the new screens in dark and light; the installed release. Not tested: signed-in accounts and
copying from the real Spotify app.

## 2026-12-25: Import via browser and app, privacy, movable tabs

- Home and the import page: “Import via browser” (Spotify, SoundCloud, YouTube) and “Import via app”
  (Spotify, Media Player, iTunes, other players). Tick all, playlists or likes; playlists and likes land
  where they belong without a review.
- YouTube accounts. Playlists can also be copied from the websites without a key.
- Settings > Privacy: privacy policy, terms, costs and refunds, contact, where data is, and
  “Delete my Audify data”. A one-time question about covers from the internet; nothing loads before.
- Sign-in asks for consent and age, with empty boxes.
- Tabs can be dragged, moved with the keyboard, and hidden with the button beside the logo.
- Fixed: the window buttons sat higher than the rest of the top row.
- Fixed: text that was too pale in light mode, and song lists that screen readers could not read as tables.
- Fixed: the client secret field had the look of a plain web page.
- Fixed: in a low window the playlists in the sidebar could not be reached.

Tested in the running app: copied SoundCloud pages, real Spotify links, all three accounts against a
stand-in server (order, likes, importing again), a folder with a playlist file, an iTunes library made
for the test, moving and hiding tabs, deleting everything with and without the copies, upgrading a
library of 2,804 songs, axe-core on every page in dark and light, and playing, queue, search, playlists
and link imports from before. No known security problems in the npm and Rust packages. Not tested: real
accounts, see “Limits” in the development notes.

## 2026-12-25: Upload media

- Import page: “Upload media” for Spotify, SoundCloud, YouTube and other links. It opens the app or
  website and fills in the links copied there.
- Fixed: buttons that open a website did nothing but show an error, because no address was allowed.

Tested in the running app: opening a site, picking up a copied link, pasting, other clipboard text being
ignored, and looking up real YouTube and Spotify links.

## 2026-12-25: Importer, colours, new name

- Renamed to Audify, new icon and logo.
- Import page: files, folders, links, Spotify, SoundCloud and computer scan, with review, progress,
  cancel, retry and history.
- Songs you do not own are kept as links and fill their place in playlists once you add them.
- Dark and light mode with twelve schemes and a colour wheel for every part of the app.
- Installer with Start menu and desktop icon, GitHub Actions, README.
- Fixed: a rescan could hang the app when a missing file had come back (database locked twice).
- Fixed: a message could cover a menu and swallow the click.
- Fixed: song lists in the smallest window with the queue open.

Tested in the running app: all six import methods (accounts against a stand-in server; links also
against the real websites), cancel, retry, restart in the middle of an import, 10,000 files, themes,
and everything from the first version again. The installer was run on Windows 11, and the installed app
imports and plays.

## 2026-12-25: First version

- Player, library, playlists in nested folders, queue, search, editing, mini player, tray, media
  keys, shortcuts and settings.
