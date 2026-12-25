/** Songs and artists that are only known by a link. */
import { useVirtualizer } from "@tanstack/react-virtual";
import { Globe, SearchCheck, Trash2, UserRound } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";

import type { Scroller } from "../../App";
import { EmptyState, IconButton, Loading } from "../../components/controls";
import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { OnlineSong } from "../../lib/types";
import { SERVICES } from "../../state/imports";
import { useQuery } from "../../state/library";
import { navigate } from "../../state/nav";
import { player } from "../../state/player";
import { attempt, openDialog } from "../../state/ui";
import { FilterField, PageError } from "../Library";
import { Cover, open, SourceLink } from "./parts";

/** Lets the user say which song in the library an online song is. */
export function findOnlineSong(song: OnlineSong): void {
  openDialog({
    type: "findSong",
    title: `Which song is “${song.title}”?`,
    query: song.title,
    run: (track) => api.linkOnlineSong(song.id, track),
  });
}

export function OnlineRow({
  song,
  onRemove,
  removeLabel,
}: {
  song: OnlineSong;
  onRemove: () => void;
  removeLabel: string;
}) {
  return (
    <>
      {song.place !== null && <span className="online-place">{song.place}</span>}
      <Cover url={song.artworkUrl} name={song.title} />
      <span className="online-title">
        <strong title={song.title}>{song.title}</strong>
        <small>{[song.artist, song.album].filter(Boolean).join(" · ")}</small>
      </span>
      {song.offered && song.trackId === null && (
        <button
          type="button"
          className="quiet-button"
          title="The creator offers this download on the track’s page"
          onClick={() => open(song.url)}
        >
          Download on SoundCloud
        </button>
      )}
      <SourceLink url={song.url} service={song.service} />
      {song.trackId !== null ? (
        <button
          type="button"
          className="button small"
          onClick={() => player.play([song.trackId!], 0, { key: "online", label: "Online Links" })}
        >
          Play my copy
        </button>
      ) : (
        <button type="button" className="button small" onClick={() => findOnlineSong(song)}>
          Find my copy
        </button>
      )}
      <IconButton icon={Trash2} size={16} label={removeLabel} onClick={onRemove} />
    </>
  );
}

export function OnlinePage({ tab, scroller }: { tab: "songs" | "artists"; scroller: Scroller }) {
  return (
    <>
      <header className="page-head">
        <h1>Online links</h1>
        <p>
          Songs and artists you saved from other services. They have no audio here. When you add a
          matching file to your library, Audify connects the two and fills it into your playlists.
        </p>
        <div className="tabs" role="tablist">
          {(["songs", "artists"] as const).map((id) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={id === tab}
              onClick={() => navigate({ page: "online", tab: id }, { replace: true })}
            >
              {id === "songs" ? "Songs" : "Artists"}
            </button>
          ))}
        </div>
      </header>
      {tab === "songs" ? <Songs scroller={scroller} /> : <Artists />}
    </>
  );
}

function Songs({ scroller }: { scroller: Scroller }) {
  const { data, error } = useQuery("online", () => api.onlineSongs(), ["playlists", "tracks"]);
  const [filter, setFilter] = useState("");
  const [all, setAll] = useState(false);
  if (error) return <PageError message={error} />;
  if (!data) return <Loading />;
  if (data.length === 0) {
    return (
      <EmptyState
        icon={Globe}
        title="No links yet"
        actions={
          <button type="button" className="button primary" onClick={() => navigate({ page: "import" })}>
            Import music
          </button>
        }
      >
        Import a playlist or paste a link, and songs you don’t own yet are kept here.
      </EmptyState>
    );
  }
  const wanted = filter.trim().toLowerCase();
  const open = data.filter((s) => s.trackId === null);
  const shown = (all ? data : open).filter((s) =>
    `${s.title} ${s.artist ?? ""} ${s.album ?? ""} ${SERVICES[s.service] ?? ""}`.toLowerCase().includes(wanted),
  );
  return (
    <>
      <div className="toolbar">
        <span className="toolbar-note">
          {open.length === 0 ? "You own all of them" : `${count(open.length, "song")} not on this PC`}
        </span>
        <span className="spacer" />
        <label className="check">
          <input type="checkbox" checked={all} onChange={(event) => setAll(event.target.checked)} />
          Show songs I own
        </label>
        <FilterField value={filter} onChange={setFilter} />
      </div>
      {shown.length === 0 ? (
        <EmptyState icon={SearchCheck} title={wanted ? "No matches" : "Nothing is missing"} />
      ) : (
        <VirtualRows songs={shown} scroller={scroller} />
      )}
    </>
  );
}

function VirtualRows({ songs, scroller }: { songs: OnlineSong[]; scroller: Scroller }) {
  const list = useRef<HTMLDivElement>(null);
  const [margin, setMargin] = useState(0);
  useLayoutEffect(() => {
    if (list.current && scroller.current) {
      const top =
        list.current.getBoundingClientRect().top - scroller.current.getBoundingClientRect().top;
      setMargin(top + scroller.current.scrollTop);
    }
  });
  const rows = useVirtualizer({
    count: songs.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => 58,
    overscan: 8,
    scrollMargin: margin,
  });
  return (
    <div ref={list} className="online-list" style={{ height: rows.getTotalSize() }}>
      {rows.getVirtualItems().map((row) => {
        const song = songs[row.index];
        return (
          <div
            key={song.id}
            className="online-row"
            style={{ position: "absolute", transform: `translateY(${row.start - margin}px)` }}
          >
            <OnlineRow
              song={song}
              removeLabel="Remove link"
              onRemove={() => void attempt(api.removeOnlineSongs([song.id]))}
            />
          </div>
        );
      })}
    </div>
  );
}

function Artists() {
  const { data, error } = useQuery("online-artists", api.onlineArtists, ["playlists", "tracks"]);
  if (error) return <PageError message={error} />;
  if (!data) return <Loading />;
  if (data.length === 0) {
    return (
      <EmptyState icon={UserRound} title="No followed artists yet">
        Connect Spotify and import “Followed artists” to see which of them are in your library.
      </EmptyState>
    );
  }
  return (
    <div className="online-list">
      {data.map((artist) => (
        <div key={artist.id} className="online-row">
          <Cover url={artist.artworkUrl} name={artist.name} kind="artist" />
          <span className="online-title">
            <strong>{artist.name}</strong>
          </span>
          <SourceLink url={artist.url} service={artist.service} />
          {artist.artistId !== null ? (
            <button
              type="button"
              className="button small"
              onClick={() => navigate({ page: "artist", id: artist.artistId! })}
            >
              Open in library
            </button>
          ) : (
            <span className="faint">Not in your library</span>
          )}
          <IconButton
            icon={Trash2}
            size={16}
            label="Remove link"
            onClick={() => void attempt(api.removeOnlineArtist(artist.id))}
          />
        </div>
      ))}
    </div>
  );
}
