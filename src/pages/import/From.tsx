/** The two ways to bring over music from elsewhere, and what each offers. */
import {
  AppWindow,
  AudioLines,
  ChevronRight,
  Cloud,
  FolderSearch,
  Globe,
  type LucideIcon,
  MonitorPlay,
  Music4,
  SquarePlay,
} from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";

import { api } from "../../lib/api";
import type { Account, MusicPlayer, Service } from "../../lib/types";
import { hasConsent } from "../../state/consent";
import { signIn, useImports } from "../../state/imports";
import { navigate } from "../../state/nav";

type Via = "browser" | "app";

export const SERVICE_ICONS: Record<Service, LucideIcon> = {
  spotify: AudioLines,
  soundcloud: Cloud,
  youtube: SquarePlay,
};

export function Method({
  icon: Icon,
  title,
  text,
  badge,
  onClick,
}: {
  icon: LucideIcon;
  title: string;
  text: string;
  badge?: ReactNode;
  onClick: () => void;
}) {
  return (
    <button type="button" className="method" onClick={onClick}>
      <span className="page-icon">
        <Icon size={24} strokeWidth={1.8} aria-hidden />
      </span>
      <span>
        <strong>{title}</strong>
        <small>{text}</small>
        {badge}
      </span>
      <ChevronRight size={18} aria-hidden />
    </button>
  );
}

/** The buttons on the home and import pages. */
export function ImportButtons() {
  return (
    <div className="methods import-buttons">
      <Method
        icon={Globe}
        title="Import via browser"
        text="Playlists and likes from Spotify, SoundCloud or YouTube."
        onClick={() => navigate({ page: "importFrom", via: "browser" })}
      />
      <Method
        icon={AppWindow}
        title="Import via app"
        text="Playlists and songs from the music apps on this PC."
        onClick={() => navigate({ page: "importFrom", via: "app" })}
      />
    </div>
  );
}

function AccountBadge({ account }: { account: Account }) {
  if (!account.connected) return null;
  return (
    <em className="chip" data-tone="good">
      Connected{account.user && ` as ${account.user}`}
    </em>
  );
}

function openService(account: Account, via: Via): void {
  navigate({ page: "importService", service: account.service, via });
  // Everything is in place, so go straight to the sign-in page.
  if (via === "browser" && account.ready && !account.connected && hasConsent(account.service)) {
    void signIn(account);
  }
}

export function ImportFromPage({ via }: { via: Via }) {
  return via === "browser" ? <FromBrowser /> : <FromApp />;
}

const OFFERS: Record<Service, string> = {
  spotify: "Playlists, Liked Songs and followed artists.",
  soundcloud: "Playlists, liked tracks and liked playlists.",
  youtube: "Playlists and liked music, also from YouTube Music.",
};

function FromBrowser() {
  const accounts = useImports((s) => s.accounts);
  return (
    <>
      <header className="page-head">
        <h1>Import via browser</h1>
        <p>
          Choose where your music is. You sign in on the website itself, come back here, and tick
          what to import.
        </p>
      </header>
      <div className="methods">
        {accounts.map((account) => (
          <Method
            key={account.service}
            icon={SERVICE_ICONS[account.service]}
            title={account.name}
            text={OFFERS[account.service]}
            badge={<AccountBadge account={account} />}
            onClick={() => openService(account, "browser")}
          />
        ))}
      </div>
    </>
  );
}

function FromApp() {
  const accounts = useImports((s) => s.accounts);
  const [apps, setApps] = useState<string[] | null>(null);
  const [[music, itunes], setPlaces] = useState<[string | null, string | null]>([null, null]);
  useEffect(() => {
    void api.mediaApps().then(setApps, () => setApps([]));
    void api.playerPlaces().then(setPlaces, () => {});
  }, []);
  const chip = (text: string, good = true) => (
    <em className="chip" data-tone={good ? "good" : undefined}>
      {text}
    </em>
  );
  const player = (player: MusicPlayer) => () => navigate({ page: "importPlayer", player });
  return (
    <>
      <header className="page-head">
        <h1>Import via app</h1>
        <p>Choose an app. Audify looks through its playlists and songs, and you tick what to import.</p>
      </header>
      <div className="methods">
        {accounts
          // YouTube has no app on Windows, and few people have SoundCloud's.
          .filter((a) => a.service === "spotify" || apps?.includes(a.service))
          .map((account) => (
            <Method
              key={account.service}
              icon={SERVICE_ICONS[account.service]}
              title={account.name}
              text="Playlists and liked songs."
              badge={
                account.connected ? (
                  <AccountBadge account={account} />
                ) : (
                  apps &&
                  (apps.includes(account.service)
                    ? chip("On this PC")
                    : chip("Not found on this PC", false))
                )
              }
              onClick={() => openService(account, "app")}
            />
          ))}
        <Method
          icon={MonitorPlay}
          title="Media Player"
          text="Your Music folder and the playlists of Windows’ own players."
          badge={music && chip("On this PC")}
          onClick={player("mediaPlayer")}
        />
        <Method
          icon={Music4}
          title="iTunes"
          text="Playlists, loved songs and all music files."
          badge={itunes && chip("Library found")}
          onClick={player("itunes")}
        />
        <Method
          icon={FolderSearch}
          title="Another app"
          text="Any folder with songs or playlist files, such as M3U."
          onClick={player("other")}
        />
      </div>
    </>
  );
}
