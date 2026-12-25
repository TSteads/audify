# Update log

Newest first. Details are in [DEVELOPMENT_NOTES.md](DEVELOPMENT_NOTES.md).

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
