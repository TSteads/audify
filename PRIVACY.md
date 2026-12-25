# Privacy policy

Last changed on 25 December 2026.

Audify is a music player that runs on your own computer. It has no servers, no Audify account, no advertising, and no tracking. The people who make Audify receive nothing about you or your music.

## What Audify keeps, and where

All of this stays on your PC:

- **Your library:** the names, artists, albums, covers and locations of your songs, your playlists, folders and likes.
- **Your listening history:** which song you played, when, and for how long. Your yearly Wrapped is worked out from it on your PC. It stays when you remove a song, and nobody else can see it.
- **Your settings,** the queue, and the page you had open last.
- **Links** to songs and artists you imported from other services.
- **Connected accounts:** your name and picture there, your client ID, and the keys the service gives Audify to read your collection. The keys are encrypted by Windows for your user account. Audify never sees your password.
- **Profiles** you save in Settings > Profiles, and the last five Audify saves by itself before you switch to another one. They hold a copy of your library, listening history and settings, but no keys or accounts.
- **A log** with technical messages, used to find problems. It can contain file names.

The library is in `%APPDATA%\app.audify.desktop`, and the log and the display cache are in `%LOCALAPPDATA%\app.audify.desktop`.

When you export a profile, Audify writes such a copy to the place you choose. Anyone you give the file to can read the library, listening history and settings in it. Audify sends it nowhere, and “Delete my Audify data” does not delete files you exported.

## When Audify goes online

Playing your own files never needs the internet. Audify only connects in these cases:

| When | With whom | What they receive |
| --- | --- | --- |
| You import a link | The website of that link | The link |
| You play a song marked Spotify, SoundCloud or YouTube, or import a playlist of SoundCloud or YouTube by its link | That service, whose own player opens inside Audify | What you play there, and what the player itself collects, as on its website |
| You connect an account and import from it | Spotify, SoundCloud or YouTube | The requests to read your playlists, likes and followed artists |
| Covers from the internet are switched on | The picture servers of these services | Which picture is needed |
| You switch on “Show what I listen to on Discord” | The Discord app on your PC, which passes it on to Discord | The title, artist, album, cover address and link of the song you play, and when it ends. Everyone who can see your Discord profile can see it |
| You choose “Check for updates” | GitHub | The request for the newest version |

As with every website, they also see your internet address. Audify only reads from your accounts and never changes anything in them.

## The clipboard

On the import pages, Audify looks at what you copied when you come back to it, or when you ask it to. It only takes links and song titles from Spotify, SoundCloud and YouTube. Everything else is ignored and not kept.

## Cookies

Audify itself does not use cookies. Sign-in happens in your own browser, where the cookies of that service apply. The players of Spotify, SoundCloud and YouTube may store cookies and similar data inside Audify when you use them, under the privacy policies of these services. So could the servers that provide covers, if you switch these on. “Delete my Audify data” removes these too.

## YouTube

Audify uses YouTube API Services to read your playlists and liked videos if you connect a YouTube account. It reads the titles, channels, lengths, categories and pictures of the videos in them, and the name and picture of your channel. This information is stored on your PC and is not shared with anyone. Songs from YouTube play in YouTube’s own embedded player, for which the [YouTube Terms of Service](https://www.youtube.com/t/terms) apply.

The [Google Privacy Policy](https://policies.google.com/privacy) applies to what Google receives. You can withdraw Audify’s access by disconnecting YouTube in Audify, or at any time in the [security settings of your Google account](https://security.google.com/settings/security/permissions).

## Other services

What other services do with your data is described in the [Spotify privacy policy](https://www.spotify.com/legal/privacy-policy/), the [SoundCloud privacy policy](https://soundcloud.com/pages/privacy) the [Discord privacy policy](https://discord.com/privacy) and the [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement).

## How long data is kept, and how to delete it

Audify keeps your data until you delete it:

- **One account:** choose Disconnect on its import page. Audify deletes the keys and everything that came from the account, except for your music files and playlists.
- **Everything:** choose “Delete my Audify data” under Settings > Privacy. Your original music files are never deleted.

Because the data is only on your PC, you can also look at it, copy it or delete it there yourself.

## Emails

Audify never asks for your email address and sends no messages, so there is nothing to unsubscribe from.

## Children

Audify collects no data from anyone, including children. To connect an account, you have to be at least 13 years old, or have the agreement of a parent or guardian. The other services have age limits of their own.

## Changes and contact

If this policy changes, the new text comes with the next version of Audify, and earlier texts stay visible in the project’s history. For questions, open an issue in the [Audify project on GitHub](https://github.com/TSteads/audify/issues). Issues are public, so please leave out anything private.
