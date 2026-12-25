import { ChevronRight, ExternalLink } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";

import privacy from "../../../PRIVACY.md?raw";
import terms from "../../../TERMS.md?raw";
import { Document } from "../../components/Document";
import { Switch } from "../../components/controls";
import { api } from "../../lib/api";
import { useImports } from "../../state/imports";
import { navigate } from "../../state/nav";
import { updateSettings, useSetting, useSettingsStore } from "../../state/settings";
import { attempt, openDialog } from "../../state/ui";
import { open } from "../import/parts";
import { Group, Row } from "./parts";

export function Privacy() {
  const covers = useSetting("onlineCovers");
  const libraryPath = useSetting("libraryPath");
  const accounts = useImports((s) => s.accounts);
  const { repository } = useSettingsStore((s) => s.info);
  const [folder, setFolder] = useState("");
  useEffect(() => {
    void api.dataFolder().then(setFolder, () => {});
  }, []);

  const deleteAll = () =>
    openDialog({
      type: "confirm",
      title: "Delete your Audify data?",
      text: "This deletes your library, playlists, likes, history, settings, saved profiles and connected accounts on this PC, and starts Audify afresh. Your original music files stay where they are. This cannot be undone.",
      confirm: "Delete everything",
      danger: true,
      option: `Also move the copies Audify made in ${libraryPath} to the Recycle Bin`,
      run: (copies) => api.deleteData(copies),
    });

  return (
    <>
      <p className="settings-summary">
        Your library and listening history stay on this PC. Audify has no tracking, no advertising
        and no Audify account.
      </p>
      <Group title="Going online">
        <Row
          title="Covers from the internet"
          text="Shows the pictures of songs and playlists you imported. They come from Spotify, SoundCloud and YouTube, which then see your internet address."
        >
          <Switch
            checked={covers === "on"}
            label="Covers from the internet"
            onChange={(on) => updateSettings({ onlineCovers: on ? "on" : "off" })}
          />
        </Row>
        {accounts.map((account) => (
          <Row
            key={account.service}
            title={account.name}
            text={
              account.connected
                ? `Connected${account.user ? ` as ${account.user}` : ""}. Audify can read your collection.`
                : "Not connected"
            }
          >
            <button
              type="button"
              className="button small"
              onClick={() =>
                navigate({ page: "importService", service: account.service, via: "browser" })
              }
            >
              {account.connected ? "Manage" : "Import"}
            </button>
          </Row>
        ))}
      </Group>

      <Group title="Your data">
        <Row title="Where it is kept" text={<span className="path">{folder}</span>}>
          <button
            type="button"
            className="button small"
            disabled={!folder}
            onClick={() => void attempt(api.revealInExplorer(folder))}
          >
            Open folder
          </button>
        </Row>
        <Row
          title="Delete my Audify data"
          text="Removes everything Audify stored on this PC. Your original music files are never deleted."
        >
          <button type="button" className="button small danger" onClick={deleteAll}>
            Delete…
          </button>
        </Row>
      </Group>

      <Text title="Privacy policy" id="privacy">
        <Document text={privacy} />
      </Text>
      <Text title="Terms of use, costs and refunds" id="terms">
        <Document text={terms} />
      </Text>

      <Group title="Who makes Audify">
        <Row
          title="A free project by TSteads"
          text="There is no company behind Audify, and nothing is sold. Questions are welcome on GitHub, where they are public."
        >
          <button
            type="button"
            className="button small"
            onClick={() => open(`https://github.com/${repository}/issues`)}
          >
            Contact <ExternalLink size={14} aria-hidden />
          </button>
        </Row>
      </Group>
    </>
  );
}

function Text({ title, id, children }: { title: string; id: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <section className="setting-group">
      <h2>
        <button
          type="button"
          className="disclosure"
          aria-expanded={open}
          aria-controls={id}
          onClick={() => setOpen(!open)}
        >
          <ChevronRight size={16} aria-hidden /> {title}
        </button>
      </h2>
      <div id={id}>{open && children}</div>
    </section>
  );
}
