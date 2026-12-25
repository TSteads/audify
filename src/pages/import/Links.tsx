/** How the imports that were started with a link are going. */
import { CircleAlert, LoaderCircle, X } from "lucide-react";

import { IconButton } from "../../components/controls";
import { count } from "../../lib/format";
import { useImports } from "../../state/imports";
import { isReading, type LinkJob, readingNow, removeJob, useOnline } from "../../state/online";
import { Running } from "./Picker";

export function LinkJobs() {
  const jobs = useOnline((s) => s.jobs);
  const current = readingNow(jobs);
  if (jobs.length === 0) return null;
  return (
    <section className="import-running" aria-label="Imports from links">
      <ul>
        {jobs.map((job) =>
          job.batch === null ? (
            <Job key={job.key} job={job} waiting={job !== current} />
          ) : (
            <Started key={job.key} job={job} batch={job.batch} />
          ),
        )}
      </ul>
    </section>
  );
}

function Started({ job, batch: id }: { job: LinkJob; batch: number }) {
  const batch = useImports((s) => s.batches.find((b) => b.id === id));
  return batch ? <Running batch={batch} note={job.note} onClose={() => removeJob(job.key)} /> : null;
}

function Job({ job, waiting }: { job: LinkJob; waiting: boolean }) {
  const reading = isReading(job);
  const share = job.total ? job.found / job.total : null;
  const text = job.error
    ? job.error
    : waiting
      ? "Waiting for the list before…"
      : job.found === 0
        ? "Opening the list…"
        : `Reading songs… ${job.total ? `${job.found} of ${job.total}` : count(job.found, "song")}`;
  return (
    <li>
      {reading ? (
        <LoaderCircle size={20} className="spinning" aria-hidden />
      ) : (
        <CircleAlert size={20} data-tone="bad" aria-hidden />
      )}
      <div>
        <strong>{job.name}</strong>
        <small role={job.error ? "alert" : undefined}>{text}</small>
        {reading && (
          <div className="progress" data-indeterminate={share === null || undefined}>
            <div style={share === null ? undefined : { width: `${share * 100}%` }} />
          </div>
        )}
      </div>
      <IconButton
        icon={X}
        size={16}
        label={reading ? "Cancel" : "Close"}
        onClick={() => removeJob(job.key)}
      />
    </li>
  );
}
