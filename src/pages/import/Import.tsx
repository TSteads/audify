import { FileMusic, FolderInput, Headphones, ScanSearch, Trash2 } from "lucide-react";

import { IconButton } from "../../components/controls";
import { relativeDate } from "../../lib/format";
import type { ImportBatch } from "../../lib/types";
import { pickFiles, pickFolders } from "../../state/importing";
import { isBusy, outcome, removeImport, shareOf, SOURCES, useImports } from "../../state/imports";
import { navigate } from "../../state/nav";
import { importLinks, isReading, useOnline } from "../../state/online";
import { ImportButtons, Method } from "./From";
import { UploadMedia } from "./Upload";

/** The label's own page. New releases appear there first. */
const NCS = "https://soundcloud.com/nocopyrightsounds/tracks";

export function ImportPage() {
  const batches = useImports((s) => s.batches);
  const ncsBusy = useOnline((s) => s.jobs.some((job) => job.list?.url === NCS && isReading(job)));
  return (
    <>
      <header className="page-head">
        <h1>Import music</h1>
        <p>You choose what is added. Importing never changes your own files.</p>
      </header>
      <ImportButtons />
      <UploadMedia />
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
          icon={Headphones}
          title="NCS music"
          text={ncsBusy ? "Reading the list…" : "All songs of NoCopyrightSounds as a playlist."}
          onClick={() => void (ncsBusy || importLinks(NCS))}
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

const STATES: Record<ImportBatch["state"], string> = {
  reading: "Reading…",
  review: "Ready to review",
  running: "Importing…",
  done: "",
};

function BatchRow({ batch }: { batch: ImportBatch }) {
  const open = () => navigate({ page: "importBatch", id: batch.id });
  const steps = useImports((s) => s.steps[batch.id]);
  const share = shareOf(steps);
  const summary = batch.state === "done" ? outcome(batch) || "Nothing imported" : STATES[batch.state];
  return (
    <li className="batch-row">
      <button type="button" onClick={open}>
        <strong>{batch.name}</strong>
        <small>
          {SOURCES[batch.source] ?? batch.source} · {relativeDate(batch.createdAt)}
        </small>
        {isBusy(batch) && (
          <span className="progress" data-indeterminate={share === null || undefined}>
            <span style={share === null ? undefined : { width: `${share * 100}%` }} />
          </span>
        )}
      </button>
      <span className="chip" data-tone={batch.counts.failed ? "bad" : isBusy(batch) ? "busy" : undefined}>
        {isBusy(batch) && share !== null ? `${Math.round(share * 100)}%` : summary}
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
