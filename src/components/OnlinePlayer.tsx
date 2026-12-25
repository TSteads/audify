/** The players of YouTube, SoundCloud and Spotify, for songs without a file.
 *
 *  The services want their players to stay visible and uncovered, so this has a
 *  place of its own below the tabs or the queue, or in a corner of the page. When
 *  that changes, the page with the players must stay where it is in the document,
 *  or it would load again and the song would stop. The players run on a page that is kept
 *  apart from Audify, see `player_page.rs`.
 */
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, LoaderCircle, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { api } from "../lib/api";
import type { OnlinePlayback, OnlineReport, SongList } from "../lib/types";
import { SERVICES } from "../state/imports";
import {
  failReading,
  finishReading,
  type LinkJob,
  readingNow,
  removeJob,
  updateJob,
  useOnline,
} from "../state/online";
import { player, usePlayer } from "../state/player";
import { attempt, toast } from "../state/ui";
import { IconButton } from "./controls";
import { panelHandle, PlayerEdge } from "./Panels";

interface Moment {
  token: number;
  turn: number;
  position: number;
  duration: number;
}

type Message =
  | { is: "ready" }
  | { is: "found"; count: number; total: number | null }
  | { is: "listed"; songs: SongList["songs"] }
  | ({ is: "playing" } & Moment)
  | ({ is: "progress" } & Moment)
  | ({ is: "paused" } & Moment)
  | { is: "ended"; token: number; turn: number }
  | { is: "failed"; token?: number; turn?: number; message: string; skip?: boolean };

type Send = (message: Record<string, unknown>) => void;

const PAGE = "https://app.audify.desktop";

/** Shows the page with the players, and exchanges messages with it. */
function usePage(onMessage: (message: Message) => void) {
  const frame = useRef<HTMLIFrameElement>(null);
  const latest = useRef(onMessage);
  latest.current = onMessage;
  const [ready, setReady] = useState(false);

  const send: Send = useCallback(
    (message) => frame.current?.contentWindow?.postMessage(message, PAGE),
    [],
  );
  useEffect(() => {
    const receive = ({ source, origin, data }: MessageEvent<Message>) => {
      if (source !== frame.current?.contentWindow || origin !== PAGE) return;
      if (data.is === "ready") setReady(true);
      else latest.current(data);
    };
    window.addEventListener("message", receive);
    return () => window.removeEventListener("message", receive);
  }, []);

  const page = (
    <iframe
      ref={frame}
      src={`${PAGE}/index.html`}
      title="Online player"
      // Everything a player needs, except leading the whole window elsewhere.
      sandbox="allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox allow-presentation"
      allow="autoplay *; encrypted-media *; fullscreen *"
      onLoad={() => send({ do: "hello" })}
    />
  );
  return { page, send, ready };
}

export function OnlinePlayer() {
  const online = usePlayer((s) => s.online);
  const job = useOnline((s) => readingNow(s.jobs));
  if (!online && !job) return null;
  return (
    <aside className="online-player" aria-label="Online player">
      {online?.service !== "spotify" && <PlayerEdge />}
      {job && <Reading key={job.key} job={job} />}
      {online && <Playing online={online} />}
    </aside>
  );
}

/** Loudness is not perceived evenly, so the slider is not either. */
const percentOf = (volume: number) => Math.round(volume * volume * 100);

function Playing({ online }: { online: OnlinePlayback }) {
  const { token, turn, jump, service, serviceId, url } = online;
  const playing = usePlayer((s) => s.playing);
  const percent = usePlayer((s) => (s.muted ? 0 : percentOf(s.volume)));
  const { page, send, ready } = usePage((message) => {
    if (!("token" in message) || message.token === undefined) return;
    const { token, turn = 0 } = message;
    const report = (report: OnlineReport) => void api.onlineReport(token, turn, report);
    if (message.is === "playing" || message.is === "progress") {
      report({ type: message.is, position: message.position, duration: message.duration });
    } else if (message.is === "paused") {
      report({ type: "paused", position: message.position });
    } else if (message.is === "ended") {
      report({ type: "ended" });
    } else {
      report({ type: "failed", message: message.message, skip: message.skip ?? false });
    }
  });

  useEffect(() => {
    if (ready) send({ do: "volume", percent });
  }, [ready, percent, send]);

  const loaded = useRef({ token: 0, jump: 0 });
  useEffect(() => {
    if (!ready) return;
    const { position } = usePlayer.getState();
    const base = { token, turn, play: playing };
    if (loaded.current.token !== token) {
      send({ do: "load", ...base, service, id: serviceId, url, start: position });
    } else {
      send({ do: "sync", ...base, seek: loaded.current.jump === jump ? null : position });
    }
    loaded.current = { token, jump };
  }, [ready, token, turn, jump, playing, service, serviceId, url, send]);

  // YouTube does not allow its player to go on in the background.
  const interrupted = useRef(false);
  useEffect(() => {
    if (service !== "youtube") return;
    // The page itself is never told when its window is minimised or hidden.
    const main = getCurrentWindow();
    const check = async () => {
      const shown = (await main.isVisible()) && !(await main.isMinimized());
      if (!shown) {
        if (!usePlayer.getState().playing) return;
        interrupted.current = true;
        void attempt(api.pause());
      } else if (interrupted.current) {
        interrupted.current = false;
        toast("YouTube only plays while Audify’s window is open, so it was paused", {
          action: { label: "Play", run: () => usePlayer.getState().playing || player.toggle() },
        });
      }
    };
    void check();
    const timer = setInterval(() => void check(), 1000);
    return () => clearInterval(timer);
  }, [service, token, playing]);

  return (
    <section data-service={service}>
      <header {...panelHandle("player")}>
        <span>Playing from {SERVICES[service]}</span>
        <IconButton
          icon={ExternalLink}
          size={15}
          label={`Open on ${SERVICES[service]}`}
          onClick={() => void attempt(openUrl(url))}
        />
      </header>
      {page}
      {service === "spotify" && (
        <p>
          Spotify usually only plays a preview here.{" "}
          <button type="button" className="text-link" onClick={() => void attempt(openUrl(url))}>
            Open in Spotify
          </button>
        </p>
      )}
    </section>
  );
}

function Reading({ job }: { job: LinkJob }) {
  const { service, source } = job.list!;
  const { page, send, ready } = usePage((message) => {
    if (message.is === "found") updateJob(job.key, { found: message.count, total: message.total });
    else if (message.is === "listed") void finishReading(job, message.songs);
    else if (message.is === "failed") failReading(job, message.message);
  });
  useEffect(() => {
    if (ready) send({ do: "list", service, source });
  }, [ready, service, source, send]);
  return (
    <section>
      <header>
        <LoaderCircle size={15} className="spinning" aria-hidden />
        <span>Reading from {SERVICES[service]}</span>
        <IconButton icon={X} size={16} label="Cancel" onClick={() => removeJob(job.key)} />
      </header>
      {page}
    </section>
  );
}
