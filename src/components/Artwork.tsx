import { convertFileSrc } from "@tauri-apps/api/core";
import { Disc3, Folder, Heart, ListMusic, type LucideIcon, Music2, Tag, UserRound } from "lucide-react";
import { useState } from "react";

import type { Playlist } from "../lib/types";
import { useSetting, useSettingsStore } from "../state/settings";

type Fallback = "song" | "album" | "artist" | "playlist" | "genre" | "folder" | "liked";

const ICONS: Record<Fallback, LucideIcon> = {
  song: Music2,
  album: Disc3,
  artist: UserRound,
  playlist: ListMusic,
  genre: Tag,
  folder: Folder,
  liked: Heart,
};

/** A steady hue per name, so items without artwork stay recognisable. */
function hue(name: string): number {
  let hash = 0;
  for (const char of name) hash = (hash * 31 + char.codePointAt(0)!) >>> 0;
  return hash % 360;
}

interface Props {
  /** A picture of the library, or the address of a cover on the web. */
  id: string | null | undefined;
  name: string;
  kind: Fallback;
  /** Thumbnails for lists, full size for headers and cards. */
  size?: "small" | "large";
  round?: boolean;
  className?: string;
}

export function Artwork({ id, name, kind, size = "small", round, className = "" }: Props) {
  const dir = useSettingsStore((s) => s.info.artworkDir);
  const [failed, setFailed] = useState<string | null>(null);
  const online = useSetting("onlineCovers") === "on";
  const web = id?.startsWith("https://") ?? false;
  const classes = `artwork ${round ? "round" : ""} ${className}`;

  if (id && failed !== id && (online || !web)) {
    const file = `${dir}\\${id}${size === "small" ? "_s" : ""}.jpg`;
    return (
      <div className={classes}>
        <img
          src={web ? id : convertFileSrc(file)}
          referrerPolicy={web ? "no-referrer" : undefined}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => setFailed(id)}
        />
      </div>
    );
  }
  const Icon = ICONS[kind];
  return (
    <div
      className={`${classes} artwork-blank`}
      data-kind={kind}
      style={{ "--hue": hue(name) } as React.CSSProperties}
      aria-hidden
    >
      <Icon strokeWidth={1.6} />
    </div>
  );
}

/** A playlist's own artwork, or a mosaic of the albums in it. */
export function PlaylistArtwork({
  playlist,
  size = "small",
  className = "",
}: {
  playlist: Playlist;
  size?: "small" | "large";
  className?: string;
}) {
  if (playlist.artwork || playlist.covers.length < 4) {
    const id = playlist.artwork ?? playlist.covers[0];
    return <Artwork id={id} name={playlist.name} kind="playlist" size={size} className={className} />;
  }
  return (
    <div className={`artwork mosaic ${className}`}>
      {playlist.covers.map((cover) => (
        <Artwork key={cover} id={cover} name="" kind="album" size={size} />
      ))}
    </div>
  );
}
