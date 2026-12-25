import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronRight, ExternalLink } from "lucide-react";
import { useDeferredValue, useEffect, useState } from "react";

import { Loading } from "../../components/controls";
import { Logo } from "../../components/TopBar";
import { compareVersions } from "../../lib/format";
import { useSettingsStore } from "../../state/settings";
import { attempt, errorText } from "../../state/ui";
import { Group, Row } from "./parts";

const CREDITS = [
  { name: "Tauri", use: "The app shell", url: "https://tauri.app" },
  { name: "Symphonia", use: "Audio decoding", url: "https://github.com/pdeljanov/Symphonia" },
  { name: "cpal", use: "Audio output", url: "https://github.com/RustAudio/cpal" },
  { name: "Lofty", use: "Reading and writing tags", url: "https://github.com/Serial-ATA/lofty-rs" },
  { name: "SQLite", use: "The library database", url: "https://sqlite.org" },
  { name: "React", use: "The interface", url: "https://react.dev" },
  { name: "Lucide", use: "Icons", url: "https://lucide.dev" },
  { name: "Hanken Grotesk", use: "The typeface", url: "https://github.com/marcologous/hanken-grotesk" },
];

type Update =
  | { state: "idle" | "checking" | "current" | "none" }
  | { state: "available"; version: string; url: string }
  | { state: "failed"; reason: string };

async function findUpdate(repository: string, version: string): Promise<Update> {
  const response = await fetch(`https://api.github.com/repos/${repository}/releases/latest`, {
    headers: { Accept: "application/vnd.github+json" },
  });
  if (response.status === 404) return { state: "none" };
  if (!response.ok) throw new Error(`GitHub answered with error ${response.status}`);
  const release: { tag_name: string } = await response.json();
  return compareVersions(release.tag_name, version) > 0
    ? {
        state: "available",
        version: release.tag_name.replace(/^v/, ""),
        url: `https://github.com/${repository}/releases/latest`,
      }
    : { state: "current" };
}

export function About() {
  const { version, repository } = useSettingsStore((s) => s.info);
  const [update, setUpdate] = useState<Update>({ state: "idle" });
  const open = (url: string) => void attempt(openUrl(url));

  const status = {
    idle: "Audify only checks when you ask it to.",
    checking: "Asking GitHub…",
    current: "You have the newest version.",
    none: "No version has been published yet.",
    available: update.state === "available" ? `Version ${update.version} is ready to download.` : "",
    failed: update.state === "failed" ? `Could not check: ${update.reason}` : "",
  }[update.state];

  return (
    <>
      <div className="about-head">
        <Logo size={64} />
        <div>
          <h2>Audify</h2>
          <p>Version {version}</p>
        </div>
      </div>

      <Group title="This app">
        <Row
          title="Updates"
          text={repository ? status : "This copy was built from source, so update it the same way."}
        >
          {repository &&
            (update.state === "available" ? (
              <button type="button" className="button primary small" onClick={() => open(update.url)}>
                Download <ExternalLink size={14} />
              </button>
            ) : (
              <button
                type="button"
                className="button small"
                disabled={update.state === "checking"}
                onClick={() => {
                  setUpdate({ state: "checking" });
                  findUpdate(repository, version).then(setUpdate, (error) =>
                    setUpdate({
                      state: "failed",
                      reason: error instanceof TypeError ? "no internet connection" : errorText(error),
                    }),
                  );
                }}
              >
                Check for updates
              </button>
            ))}
        </Row>
        {repository && (
          <Row title="Source code" text={`github.com/${repository}`}>
            <button
              type="button"
              className="button small"
              onClick={() => open(`https://github.com/${repository}`)}
            >
              GitHub <ExternalLink size={14} />
            </button>
          </Row>
        )}
        <Row
          title="Licence"
          text="MIT. Free to use, change and share. Your music and listening history stay on this computer."
        />
      </Group>

      <Group title="Credits">
        {CREDITS.map(({ name, use, url }) => (
          <Row key={name} title={name} text={use}>
            <button type="button" className="quiet-button" onClick={() => open(url)}>
              Website <ExternalLink size={13} />
            </button>
          </Row>
        ))}
      </Group>

      <Licences />
    </>
  );
}

interface LicenceData {
  packages: { name: string; version: string; licence: string; url: string | null; texts: number[] }[];
  texts: string[];
}

function Licences() {
  const [open, setOpen] = useState(false);
  const [data, setData] = useState<LicenceData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [shown, setShown] = useState<string | null>(null);
  const filter = useDeferredValue(text.trim().toLowerCase());

  useEffect(() => {
    if (!open || data) return;
    fetch("/licences.json")
      .then((response) => response.json())
      .then(setData, (problem) => setError(errorText(problem)));
  }, [open, data]);

  return (
    <section className="setting-group">
      <h2>
        <button
          type="button"
          className="disclosure"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          <ChevronRight size={16} /> Open-source licences
        </button>
      </h2>
      {open && error && <p className="settings-summary">{error}</p>}
      {open && !data && !error && <Loading />}
      {open && data && (
        <>
          <input
            className="licence-filter"
            value={text}
            placeholder={`Find one of ${data.packages.length} packages`}
            aria-label="Find a package"
            onChange={(event) => setText(event.target.value)}
          />
          <ul className="setting-rows licences">
            {data.packages
              .filter((p) => p.name.toLowerCase().includes(filter))
              .map((p) => {
                const key = `${p.name}@${p.version}`;
                return (
                  <li key={key}>
                    <button
                      type="button"
                      aria-expanded={shown === key}
                      onClick={() => setShown(shown === key ? null : key)}
                    >
                      <strong>{p.name}</strong> {p.version}
                      <span>{p.licence}</span>
                    </button>
                    {shown === key && (
                      <div>
                        {p.url?.startsWith("https://") && (
                          <button
                            type="button"
                            className="quiet-button"
                            onClick={() => void attempt(openUrl(p.url!))}
                          >
                            {p.url.replace("https://", "")}
                          </button>
                        )}
                        {p.texts.length === 0 && <p>The package does not include a licence text.</p>}
                        {p.texts.map((index) => (
                          <pre key={index}>{data.texts[index]}</pre>
                        ))}
                      </div>
                    )}
                  </li>
                );
              })}
          </ul>
        </>
      )}
    </section>
  );
}
