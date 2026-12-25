/** The yearly look back, told page by page. */
import { ChevronLeft, ChevronRight, ListPlus, Play, X } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";

import { count } from "../lib/format";
import {
  dayOf,
  hourOf,
  inHours,
  listeningStyle,
  monthName,
  peak,
  wholeMinutes,
} from "../lib/recap";
import type { Recap, Top } from "../lib/types";
import { player } from "../state/player";
import { closeWrapped, saveTopSongs, useWrapped } from "../state/wrapped";
import { Artwork } from "./Artwork";
import { IconButton } from "./controls";

export function WrappedStory() {
  const recap = useWrapped((s) => s.open);
  return recap && <Story recap={recap} />;
}

function Story({ recap }: { recap: Recap }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [index, setIndex] = useState(0);
  const pages = pagesOf(recap);
  const last = pages.length - 1;
  const go = (step: number) => setIndex((i) => Math.max(0, Math.min(last, i + step)));

  useEffect(() => {
    const element = dialog.current!;
    element.showModal();
    return () => element.close();
  }, []);

  return (
    <dialog
      ref={dialog}
      className="story"
      data-tone={index % 2 ? "calm" : "loud"}
      aria-label={`Your ${recap.year} Wrapped`}
      onCancel={(event) => {
        event.preventDefault();
        closeWrapped();
      }}
      onKeyDown={(event) => {
        // The player's own keys do nothing while the story is open.
        event.stopPropagation();
        if (event.key === "ArrowRight") go(1);
        if (event.key === "ArrowLeft") go(-1);
      }}
    >
      <header>
        <span className="story-steps" aria-hidden>
          {pages.map((_, i) => (
            <i key={i} data-done={i <= index || undefined} />
          ))}
        </span>
        <span>Your {recap.year} Wrapped</span>
        <IconButton icon={X} label="Close" onClick={closeWrapped} />
      </header>
      <div className="story-page" key={index} aria-live="polite">
        {pages[index]}
      </div>
      <footer>
        <IconButton icon={ChevronLeft} size={22} label="Back" disabled={index === 0} onClick={() => go(-1)} />
        <span>
          {index + 1} of {pages.length}
        </span>
        <IconButton
          icon={ChevronRight}
          size={22}
          label="Next"
          autoFocus
          disabled={index === last}
          onClick={() => go(1)}
        />
      </footer>
    </dialog>
  );
}

function pagesOf(recap: Recap): ReactNode[] {
  const { topSongs, topArtists, topAlbums, topGenres, busiest, first, repeated, streak } = recap;
  const [song, artist] = [topSongs[0], topArtists[0]];
  const month = peak(recap.months);
  const hour = peak(recap.hours);
  const style = listeningStyle(recap);
  return [
    <>
      <p>That was</p>
      <strong className="story-huge">{recap.year}</strong>
      <p>
        Your year in music, counted on this PC and only for you.
      </p>
    </>,
    <>
      <p>You listened for</p>
      <strong className="story-huge">{wholeMinutes(recap.seconds).toLocaleString()}</strong>
      <p>
        {wholeMinutes(recap.seconds) === 1 ? "minute" : "minutes"}
        {recap.seconds >= 3600 && `, which is ${inHours(recap.seconds)}`}. There was music on{" "}
        {count(recap.days, "day")}.
      </p>
    </>,
    song && (
      <>
        <p>Your most played song</p>
        <Artwork id={song.artwork} name={song.name} kind="song" size="large" className="story-cover" />
        <strong className="story-big">{song.name}</strong>
        <p>
          {song.by}
          <br />
          {count(song.plays, "play")}, {inHours(song.seconds)}
        </p>
      </>
    ),
    topSongs.length > 1 && (
      <>
        <p>Your top {topSongs.length} of {count(recap.songs, "song")}</p>
        <TopList items={topSongs} kind="song" />
      </>
    ),
    artist && (
      <>
        <p>Your top artist</p>
        <strong className="story-big">{artist.name}</strong>
        <p>{inHours(artist.seconds)} together</p>
        {topArtists.length > 1 && <TopList items={topArtists.slice(1)} kind="artist" from={2} />}
        <p>
          You heard {count(recap.artists, "artist")}
          {recap.newArtists !== null && recap.newArtists > 0 && `, ${recap.newArtists.toLocaleString()} of them for the first time`}
          .
        </p>
      </>
    ),
    topAlbums.length > 0 && (
      <>
        <p>Your top albums</p>
        <TopList items={topAlbums} kind="album" />
      </>
    ),
    topGenres.length > 0 && (
      <>
        <p>The sound of your year</p>
        <ol className="story-genres">
          {topGenres.map((genre) => (
            <li key={genre.name}>{genre.name}</li>
          ))}
        </ol>
      </>
    ),
    month >= 0 && (
      <>
        <p>Your biggest month</p>
        <strong className="story-big">{monthName(month)}</strong>
        <Bars
          values={recap.months}
          labels={recap.months.map((_, i) => monthName(i, "narrow"))}
          names={recap.months.map((_, i) => monthName(i))}
        />
        {busiest && (
          <p>
            Your biggest day was {dayOf(busiest.date)}, with {inHours(busiest.seconds)} of music.
          </p>
        )}
      </>
    ),
    hour >= 0 && (
      <>
        <p>You are a</p>
        <strong className="story-big">{style.name}</strong>
        <p>{style.text}</p>
        <Bars
          values={recap.hours}
          labels={recap.hours.map((_, i) => (i % 6 === 0 ? hourOf(i) : ""))}
          names={recap.hours.map((_, i) => hourOf(i))}
        />
        <p>You listened most around {hourOf(hour)}.</p>
      </>
    ),
    (first || repeated || streak) && (
      <>
        <p>Moments of {recap.year}</p>
        <dl className="story-moments">
          {first && (
            <Moment name={`The first song, on ${dayOf(first.date)}`} value={first.title} by={first.artist} />
          )}
          {repeated && (
            <Moment
              name={`Played ${repeated.plays} times on ${dayOf(repeated.date)}`}
              value={repeated.title}
              by={repeated.artist}
            />
          )}
          {streak && (
            <Moment
              name={`${dayOf(streak.from)} to ${dayOf(streak.to)}`}
              value={`${streak.days} days in a row`}
              by="with music on every one of them"
            />
          )}
        </dl>
      </>
    ),
    <Summary recap={recap} />,
  ].filter(Boolean);
}

function Moment({ name, value, by }: { name: string; value: string; by: string }) {
  return (
    <div>
      <dt>{name}</dt>
      <dd>
        <strong>{value}</strong>
        {by}
      </dd>
    </div>
  );
}

export function TopList({
  items,
  kind,
  from = 1,
}: {
  items: Top[];
  kind: "song" | "artist" | "album";
  from?: number;
}) {
  return (
    <ol className="top-list" start={from}>
      {items.map((item, i) => (
        <li key={`${item.name}\n${item.by}`}>
          <span className="top-place">{i + from}</span>
          <Artwork id={item.artwork} name={item.name} kind={kind} round={kind === "artist"} />
          <span className="track-text">
            <span className="track-title">{item.name}</span>
            <span className="track-artist">{item.by ?? inHours(item.seconds)}</span>
          </span>
          <span className="top-count">{count(item.plays, "play")}</span>
        </li>
      ))}
    </ol>
  );
}

/** Listening time over the year or the day. The largest bar stands out. */
export function Bars({
  values,
  labels,
  names,
}: {
  values: number[];
  labels: string[];
  names: string[];
}) {
  const highest = peak(values);
  const most = values[highest] ?? 1;
  return (
    <ul className="bars">
      {values.map((value, i) => (
        <li
          key={names[i]}
          title={`${names[i]}: ${inHours(value)}`}
          aria-label={`${names[i]}: ${inHours(value)}`}
          data-peak={i === highest || undefined}
        >
          <i style={{ height: `${value > 0 ? Math.max(3, (value / most) * 100) : 0}%` }} />
          <small>{labels[i]}</small>
        </li>
      ))}
    </ul>
  );
}

export function TopSongButtons({ recap }: { recap: Recap }) {
  const [saved, setSaved] = useState(false);
  if (recap.playlist.length === 0) return null;
  return (
    <div className="top-buttons">
      <button
        type="button"
        className="button primary"
        onClick={() => player.play(recap.playlist, undefined, { key: `wrapped:${recap.year}`, label: `Top Songs ${recap.year}` })}
      >
        <Play size={16} fill="currentColor" /> Play my top songs
      </button>
      <button
        type="button"
        className="button"
        disabled={saved}
        onClick={() => void saveTopSongs(recap).then(setSaved)}
      >
        <ListPlus size={16} /> {saved ? "In your playlists" : "Save as a playlist"}
      </button>
    </div>
  );
}

function Summary({ recap }: { recap: Recap }) {
  return (
    <>
      <p>
        {recap.year}: {inHours(recap.seconds)}
      </p>
      <div className="story-summary">
        <Names title="Top songs" items={recap.topSongs} />
        <Names title="Top artists" items={recap.topArtists} />
      </div>
      <TopSongButtons recap={recap} />
    </>
  );
}

function Names({ title, items }: { title: string; items: Top[] }) {
  return (
    <section>
      <h3>{title}</h3>
      <ol>
        {items.map((item) => (
          <li key={`${item.name}\n${item.by}`}>{item.name}</li>
        ))}
      </ol>
    </section>
  );
}
