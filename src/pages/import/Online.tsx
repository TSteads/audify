/** Songs and artists that are only known by a link. */
import { useVirtualizer } from "@tanstack/react-virtual";
import { Globe, SearchCheck, Trash2, UserRound } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState } from "react";

import type { Scroller } from "../../App";
import { EmptyState, IconButton, Loading } from "../../components/controls";
import { findOwnCopy } from "../../components/menus";
import { ServiceTabs, usePicked } from "../../components/ServiceTabs";
import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { OnlineSong } from "../../lib/types";
import { SERVICES } from "../../state/imports";
import { useQuery } from "../../state/library";
import { navigate } from "../../state/nav";
import { player } from "../../state/player";
import { attempt } from "../../state/ui";
import { FilterField, PageError } from "../Library";
import { Cover, open, SourceLink } from "./parts";

function OnlineRow({ song }: { song: OnlineSong }) {
  const playable = song.trackId ?? song.entryId;
  return (
    <>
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
      {song.trackId === null && (
        <button
          type="button"
          className="button small"
          onClick={() => findOwnCopy(song.id, song.title)}
        >
          Use my own file
        </button>
      )}
      {playable !== null && (
        <button
          type="button"
          className="button small"
          onClick={() => player.play([playable], 0, { key: "online", label: "Online songs" })}
        >
          {song.trackId === null ? "Play" : "Play my copy"}
        </button>
      )}
      <IconButton
        icon={Trash2}
        size={16}
        label="Remove from Audify"
        onClick={() => void attempt(api.removeOnlineSongs([song.id]))}
      />
    </>
  );
}

export function OnlinePage({ tab, scroller }: { tab: "songs" | "artists"; scroller: Scroller }) {
  return (
    <>
      <header className="page-head">
        <h1>Online songs</h1>
        <p>
          Songs and artists you brought over from other services. Songs play here in the service’s
          own player. When you add a matching file to your library, it takes over by itself.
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

const ORDERS: { label: string; compare?: (a: OnlineSong, b: OnlineSong) => number }[] = [
  { label: "Recently added" },
  { label: "Title", compare: (a, b) => a.title.localeCompare(b.title) },
  {
    label: "Artist",
    compare: (a, b) =>
      (a.artist ?? "\uffff").localeCompare(b.artist ?? "\uffff") || a.title.localeCompare(b.title),
  },
];

function servicesOf(songs: OnlineSong[]): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const { service } of songs) counts[service] = (counts[service] ?? 0) + 1;
  return counts;
}

function Songs({ scroller }: { scroller: Scroller }) {
  const { data, error } = useQuery("online", () => api.onlineSongs(), ["playlists", "tracks"]);
  const [filter, setFilter] = useState("");
  const [all, setAll] = useState(false);
  const [order, setOrder] = useState(0);
  const available = useMemo(() => data && servicesOf(data), [data]);
  const service = usePicked("online", available);
  if (error) return <PageError message={error} />;
  if (!data) return <Loading />;
  if (data.length === 0) {
    return (
      <EmptyState
        icon={Globe}
        title="No online songs yet"
        actions={
          <button type="button" className="button primary" onClick={() => navigate({ page: "import" })}>
            Import music
          </button>
        }
      >
        Import a playlist or paste a link, and the songs are kept here.
      </EmptyState>
    );
  }
  const wanted = filter.trim().toLowerCase();
  const open = data.filter((s) => s.trackId === null);
  const listed = all ? data : open;
  const shown = listed.filter(
    (s) =>
      (!service || s.service === service) &&
      `${s.title} ${s.artist ?? ""} ${s.album ?? ""} ${SERVICES[s.service] ?? ""}`.toLowerCase().includes(wanted),
  );
  const { compare } = ORDERS[order];
  if (compare) shown.sort(compare);
  return (
    <>
      <ServiceTabs
        place="online"
        available={available!}
        counts={servicesOf(listed)}
        picked={service}
      />
      <div className="toolbar">
        <span className="toolbar-note">
          {open.length === 0
            ? "You have your own file of every song"
            : `${count(open.length, "song")} without a file of your own`}
        </span>
        <span className="spacer" />
        <label className="check">
          <input type="checkbox" checked={all} onChange={(event) => setAll(event.target.checked)} />
          Show songs I have a file of
        </label>
        <FilterField value={filter} onChange={setFilter} />
        <select
          className="select"
          aria-label="Sort by"
          value={order}
          onChange={(event) => setOrder(Number(event.target.value))}
        >
          {ORDERS.map(({ label }, i) => (
            <option key={label} value={i}>
              {label}
            </option>
          ))}
        </select>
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
            <OnlineRow song={song} />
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
