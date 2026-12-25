import {
  AudioLines,
  ChevronRight,
  Cloud,
  FileMusic,
  FolderInput,
  Link2,
  type LucideIcon,
  ScanSearch,
  Trash2,
} from "lucide-react";
import { type ReactNode, useState } from "react";

import { IconButton } from "../../components/controls";
import { api } from "../../lib/api";
import { relativeDate } from "../../lib/format";
import type { Account, ImportBatch } from "../../lib/types";
import { pickFiles, pickFolders } from "../../state/importing";
import { isBusy, outcome, removeImport, review, SOURCES, useImports } from "../../state/imports";
import { navigate } from "../../state/nav";

function Method({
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
        <Icon size={24} strokeWidth={1.8} />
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

function AccountBadge({ account }: { account: Account | undefined }) {
  if (!account?.connected) return null;
  return (
    <em className="chip" data-tone="good">
      Connected{account.user && ` as ${account.user}`}
    </em>
  );
}

export function ImportPage() {
  const accounts = useImports((s) => s.accounts);
  const batches = useImports((s) => s.batches);
  const account = (service: string) => accounts.find((a) => a.service === service);
  return (
    <>
      <header className="page-head">
        <h1>Import music</h1>
        <p>You see what was found before anything is added. Importing never changes your own files.</p>
      </header>
      <LinkField />
      <div className="methods">
        <Method
          icon={FileMusic}
          title="Upload files"
          text="Pick one or more music files."
          onClick={() => void pickFiles()}
        />
        <Method
          icon={FolderInput}
          title="Import folder"
          text="Pick folders, with everything inside them."
          onClick={() => void pickFolders()}
        />
        <Method
          icon={ScanSearch}
          title="Scan computer"
          text="Search the places you choose for music."
          onClick={() => navigate({ page: "importScan" })}
        />
        <Method
          icon={AudioLines}
          title={account("spotify")?.connected ? "Spotify" : "Connect Spotify"}
          text="Rebuild your playlists with songs you own."
          badge={<AccountBadge account={account("spotify")} />}
          onClick={() => navigate({ page: "importService", service: "spotify" })}
        />
        <Method
          icon={Cloud}
          title={account("soundcloud")?.connected ? "SoundCloud" : "Connect SoundCloud"}
          text="Bring over your playlists and likes."
          badge={<AccountBadge account={account("soundcloud")} />}
          onClick={() => navigate({ page: "importService", service: "soundcloud" })}
        />
      </div>
      {batches.length > 0 && (
        <section>
          <h2 className="section-title">Your imports</h2>
          <ul className="batches">
            {batches.map((batch) => (
              <BatchRow key={batch.id} batch={batch} />
            ))}
          </ul>
        </section>
      )}
    </>
  );
}

function LinkField() {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <form
      className="link-field"
      onSubmit={(event) => {
        event.preventDefault();
        setBusy(true);
        void review(api.importReadLinks(text)).then(() => setBusy(false));
      }}
    >
      <label htmlFor="import-links">
        <Link2 size={18} aria-hidden /> Import from URL
      </label>
      <div>
        <textarea
          id="import-links"
          value={text}
          rows={Math.min(6, Math.max(1, text.split("\n").length))}
          placeholder="Paste a link to a song, album, playlist or MP3 file"
          spellCheck={false}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              event.currentTarget.form!.requestSubmit();
            }
          }}
        />
        <button type="submit" className="button primary" disabled={busy || !text.trim()}>
          Look up
        </button>
      </div>
      <small>
        Direct links to audio files and archive.org can be downloaded. YouTube, YouTube Music,
        Spotify and SoundCloud do not allow that, so their songs are matched with files you own.
      </small>
    </form>
  );
}

const STATES: Record<ImportBatch["state"], string> = {
  reading: "Reading…",
  review: "Ready to review",
  running: "Importing…",
  done: "",
};

function BatchRow({ batch }: { batch: ImportBatch }) {
  const open = () => navigate({ page: "importBatch", id: batch.id });
  const summary = batch.state === "done" ? outcome(batch) || "Nothing imported" : STATES[batch.state];
  return (
    <li className="batch-row">
      <button type="button" onClick={open}>
        <strong>{batch.name}</strong>
        <small>
          {SOURCES[batch.source] ?? batch.source} · {relativeDate(batch.createdAt)}
        </small>
      </button>
      <span className="chip" data-tone={batch.counts.failed ? "bad" : isBusy(batch) ? "busy" : undefined}>
        {summary}
      </span>
      <IconButton
        icon={Trash2}
        size={16}
        label="Remove from this list"
        onClick={() => void removeImport(batch.id)}
      />
    </li>
  );
}
