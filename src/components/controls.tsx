/** Small building blocks used throughout the interface. */
import { Heart, type LucideIcon, Pause, Play } from "lucide-react";
import type { ButtonHTMLAttributes, ReactNode } from "react";

import { api } from "../lib/api";
import { attempt } from "../state/ui";

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  icon: LucideIcon;
  label: string;
  size?: number;
  active?: boolean;
  filled?: boolean;
}

export function IconButton({
  icon: Icon,
  label,
  size = 18,
  active,
  filled,
  className = "",
  children,
  ...rest
}: IconButtonProps) {
  return (
    <button
      type="button"
      className={`icon-button ${active ? "active" : ""} ${className}`}
      aria-label={label}
      aria-pressed={active}
      title={label}
      {...rest}
    >
      <Icon size={size} fill={filled ? "currentColor" : "none"} />
      {children}
    </button>
  );
}

export function LikeButton({
  id,
  liked,
  size = 17,
  disabled,
}: {
  id: number;
  liked: boolean;
  size?: number;
  disabled?: boolean;
}) {
  return (
    <IconButton
      icon={Heart}
      size={size}
      filled={liked}
      active={liked}
      disabled={disabled}
      className="like-button"
      label={liked ? "Remove from Liked Songs" : "Add to Liked Songs"}
      onClick={(e) => {
        e.stopPropagation();
        void attempt(api.setLiked([id], !liked));
      }}
    />
  );
}

export function PlayButton({
  playing,
  size = 52,
  label = "Play",
  onClick,
  disabled,
}: {
  playing: boolean;
  size?: number;
  label?: string;
  onClick: (event: React.MouseEvent) => void;
  disabled?: boolean;
}) {
  const Icon = playing ? Pause : Play;
  return (
    <button
      type="button"
      className="play-button"
      style={{ width: size, height: size }}
      aria-label={playing ? "Pause" : label}
      title={playing ? "Pause" : label}
      onClick={onClick}
      disabled={disabled}
    >
      <Icon size={size * 0.42} fill="currentColor" strokeWidth={1.5} data-play={!playing || undefined} />
    </button>
  );
}

/** Covers the artwork of a song in a list. */
export function CoverPlay({
  playing,
  title,
  onClick,
}: {
  playing: boolean;
  title: string;
  onClick: () => void;
}) {
  const Icon = playing ? Pause : Play;
  return (
    <button
      type="button"
      className="cover-play"
      aria-label={playing ? "Pause" : `Play ${title}`}
      title={playing ? "Pause" : "Play"}
      onClick={(event) => {
        event.stopPropagation();
        onClick();
      }}
    >
      <Icon size={18} fill="currentColor" strokeWidth={1.5} />
    </button>
  );
}

export function Switch({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      className="switch"
      onClick={() => onChange(!checked)}
    />
  );
}

export function EmptyState({
  icon: Icon,
  title,
  children,
  actions,
}: {
  icon: LucideIcon;
  title: string;
  children?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="empty-state">
      <div className="empty-icon">
        <Icon size={30} strokeWidth={1.6} />
      </div>
      <h2>{title}</h2>
      {children && <p>{children}</p>}
      {actions && <div className="empty-actions">{actions}</div>}
    </div>
  );
}

export function Loading() {
  return (
    <div className="loading" role="status" aria-label="Loading">
      <span />
      <span />
      <span />
    </div>
  );
}

/** Animated bars next to the song that is playing. */
export function Equaliser({ playing }: { playing: boolean }) {
  return (
    <span className="equaliser" data-playing={playing || undefined} aria-hidden>
      <i />
      <i />
      <i />
    </span>
  );
}
