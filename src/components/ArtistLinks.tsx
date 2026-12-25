import { Fragment, type MouseEvent } from "react";

import type { Credit } from "../lib/types";
import { navigate } from "../state/nav";

/** Everyone who made a song or an album, each leading to their own page. */
export function ArtistLinks({
  artists,
  name,
  className = "",
}: {
  artists: Credit[];
  /** Shown while the artists are not told apart yet. */
  name: string;
  className?: string;
}) {
  if (artists.length === 0) return <span className={`artist-links ${className}`}>{name}</span>;
  const go = (id: number) => (event: MouseEvent) => {
    // Rows select or play on a click.
    event.stopPropagation();
    navigate({ page: "artist", id });
  };
  return (
    <span className={`artist-links ${className}`} title={artists.map((a) => a.name).join(", ")}>
      {artists.map((artist, index) => (
        <Fragment key={artist.id}>
          {index > 0 && ", "}
          <button type="button" className="artist-link" onClick={go(artist.id)}>
            {artist.name}
          </button>
        </Fragment>
      ))}
    </span>
  );
}
