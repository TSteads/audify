/** Bringing in playlists, likes and songs by their links. */
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  AppWindow,
  AudioLines,
  ClipboardPaste,
  Cloud,
  ExternalLink,
  Link2,
  type LucideIcon,
  SquarePlay,
} from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";

import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { Service } from "../../lib/types";
import { navigate } from "../../state/nav";
import { importLinks } from "../../state/online";
import { toast, toastError } from "../../state/ui";
import { LinkJobs } from "./Links";
import { open } from "./parts";

type SourceId = "spotify" | "soundcloud" | "youtube" | "link";

interface Source {
  id: SourceId;
  name: string;
  icon: LucideIcon;
  title: string;
  /** Address that starts the app, for services that have one. */
  app?: string;
  sites: { label: string; url: string }[];
  find: string;
  copy: ReactNode;
  placeholder: string;
  note: string;
  account: { service: Service; offers: string } | null;
}

const SOURCES: Source[] = [
  {
    id: "spotify",
    name: "Spotify",
    title: "Import songs from Spotify",
    icon: AudioLines,
    app: "spotify:",
    sites: [{ label: "Open website", url: "https://open.spotify.com" }],
    find: "Find a song on Spotify.",
    copy: <>Open its “…” menu, then choose Share and copy the link.</>,
    placeholder: "https://open.spotify.com/track/…",
    note: "Spotify does not let other apps download its music. Your own files are used where you have them. Other songs play in Spotify’s player, which usually only gives other apps a preview.",
    account: { service: "spotify", offers: "whole playlists, liked songs and artists" },
  },
  {
    id: "soundcloud",
    name: "SoundCloud",
    title: "Import playlists and likes with a link",
    icon: Cloud,
    app: "soundcloud:",
    sites: [{ label: "Open website", url: "https://soundcloud.com" }],
    find: "Open a playlist or a track. For all your likes, open your own profile.",
    copy: <>Choose Share and copy the link.</>,
    placeholder: "https://soundcloud.com/your-name",
    note: "Everything that is public is imported at once, and plays in SoundCloud’s own player inside Audify. SoundCloud does not let other apps download its music.",
    account: { service: "soundcloud", offers: "private playlists" },
  },
  {
    id: "youtube",
    name: "YouTube",
    title: "Import playlists with a link",
    icon: SquarePlay,
    sites: [
      { label: "Open YouTube", url: "https://www.youtube.com" },
      { label: "Open YouTube Music", url: "https://music.youtube.com" },
    ],
    find: "Open a playlist or a song. Playlists have to be public or unlisted.",
    copy: <>Choose Share and copy the link.</>,
    placeholder: "https://www.youtube.com/playlist?list=…",
    note: "The whole playlist is imported at once, and plays in YouTube’s own player inside Audify. YouTube does not let other apps download its music.",
    account: { service: "youtube", offers: "private playlists and likes" },
  },
  {
    id: "link",
    name: "Other link",
    title: "Download from a link",
    icon: Link2,
    sites: [],
    find: "",
    copy: null,
    placeholder: "https://example.com/song.mp3",
    note: "Links that lead straight to an audio file, and items on archive.org, can be downloaded.",
    account: null,
  },
];

/** Stays the same while the app is open. */
let lastSource: SourceId = "spotify";

/** With `only`, it is about a single service, and part of that service's page. */
export function UploadMedia({ only }: { only?: Service }) {
  const [selected, setSelected] = useState<SourceId>(only ?? lastSource);
  const [apps, setApps] = useState<string[]>([]);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const field = useRef<HTMLTextAreaElement>(null);
  /** Set once the user went to a service from here, to pick up what they copy there. */
  const visit = useRef<{ service: SourceId; seen: Set<string> } | null>(null);
  const source = SOURCES.find((s) => s.id === selected)!;

  /** Adds links on lines of their own, leaving out those that are there already. */
  const add = (links: string[]) => {
    const lines = (field.current?.value ?? "").split(/\s+/).filter(Boolean);
    const fresh = [...new Set(links)].filter((link) => !lines.includes(link));
    if (fresh.length > 0) setText([...lines, ...fresh].join("\n"));
    return fresh.length;
  };

  useEffect(() => {
    void api.mediaApps().then(setApps, () => {});
  }, []);

  useEffect(() => {
    const stop = getCurrentWindow().onFocusChanged(async ({ payload: focused }) => {
      const current = visit.current;
      if (!focused || !current) return;
      const links = await api.copiedLinks(current.service).catch(() => []);
      const added = add(links.filter((link) => !current.seen.has(link)));
      for (const link of links) current.seen.add(link);
      if (added > 0) toast(`${count(added, "copied link")} added`);
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    // Ctrl+V works anywhere on the page, not just in the field.
    const onPaste = (event: ClipboardEvent) => {
      if ((event.target as Element).closest?.("input, textarea")) return;
      const links = (event.clipboardData?.getData("text") ?? "")
        .split(/\s+/)
        .filter((word) => /^(https?:\/\/|spotify:)/.test(word));
      if (links.length === 0) return;
      event.preventDefault();
      add(links);
      field.current?.focus();
    };
    document.addEventListener("paste", onPaste);
    return () => document.removeEventListener("paste", onPaste);
  }, []);

  const choose = (id: SourceId) => {
    lastSource = id;
    visit.current = null;
    setSelected(id);
  };

  const go = async (url: string) => {
    // What is on the clipboard already was not copied for this.
    const before = await api.copiedLinks(source.id).catch(() => []);
    visit.current = { service: source.id, seen: new Set(before) };
    open(url);
  };

  const paste = async () => {
    try {
      const links = await api.copiedLinks();
      if (links.length > 0) add(links);
      else toast("There is no music link on the clipboard");
      field.current?.focus();
    } catch (error) {
      toastError(error);
    }
  };

  return (
    <>
    <LinkJobs />
    <section className="upload" aria-labelledby="upload-title">
      <h2 id="upload-title">{only ? source.title : "Upload media"}</h2>
      {!only && <div className="upload-sources" role="tablist" aria-label="Where the music is">
        {SOURCES.map(({ id, name, icon: Icon }) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={id === selected}
            onClick={() => choose(id)}
          >
            <Icon size={18} strokeWidth={1.9} aria-hidden /> {name}
          </button>
        ))}
      </div>}

      {source.sites.length > 0 && (
        <ol>
          <li>
            <div>
              {source.find}
              <span className="upload-open">
                {source.app && apps.includes(source.id) && (
                  <button type="button" className="button small" onClick={() => void go(source.app!)}>
                    <AppWindow size={15} /> Open app
                  </button>
                )}
                {source.sites.map(({ label, url }) => (
                  <button
                    key={url}
                    type="button"
                    className="button small"
                    onClick={() => void go(url)}
                  >
                    <ExternalLink size={15} /> {label}
                  </button>
                ))}
              </span>
            </div>
          </li>
          <li>
            <div>{source.copy}</div>
          </li>
          <li>
            <div>Come back here. The link is filled in for you, or paste it yourself.</div>
          </li>
        </ol>
      )}

      <form
        onSubmit={(event) => {
          event.preventDefault();
          setBusy(true);
          void importLinks(text).then((taken) => {
            setBusy(false);
            if (taken) setText("");
          });
        }}
      >
        <textarea
          ref={field}
          id="import-links"
          aria-label="Links to import"
          value={text}
          rows={Math.min(6, Math.max(1, text.split("\n").length))}
          placeholder={source.placeholder}
          spellCheck={false}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              event.currentTarget.form!.requestSubmit();
            }
          }}
        />
        <button type="button" className="button" onClick={() => void paste()}>
          <ClipboardPaste size={16} /> Paste
        </button>
        <button type="submit" className="button primary" disabled={busy || !text.trim()}>
          {busy ? "Looking…" : "Import"}
        </button>
      </form>
      <small>{source.note}</small>

      {source.account && !only && (
        <p className="upload-account">
          To bring over {source.account.offers}, use “Import via browser”.
          <button
            type="button"
            className="button small"
            onClick={() => navigate({ page: "importService", service: source.account!.service, via: "browser" })}
          >
            Import from {source.name}
          </button>
        </p>
      )}
    </section>
    </>
  );
}
