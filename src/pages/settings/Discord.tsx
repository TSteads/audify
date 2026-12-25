import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import { api } from "../../lib/api";
import type { DiscordStatus } from "../../lib/types";
import { updateSettings, useSetting } from "../../state/settings";
import { toastError } from "../../state/ui";
import { Group, Row, SwitchRow } from "./parts";

const PORTAL = "https://discord.com/developers/applications";

function describe(status: DiscordStatus | null): string {
  switch (status?.state) {
    case "connected":
      return "Connected. Your profile shows the song while it plays.";
    case "waiting":
      return "Discord is not open. Audify connects as soon as it is.";
    case "noApplication":
      return "Almost there: add an application ID below.";
    case "refused":
      return `Discord did not accept the application ID (${status.reason}).`;
    default:
      return "Connecting…";
  }
}

export function Discord() {
  const on = useSetting("discord");
  const saved = useSetting("discordApp");
  const [id, setId] = useState(saved);
  useEffect(() => setId(saved), [saved]);
  const [status, setStatus] = useState<DiscordStatus | null>(null);
  const load = useCallback(() => void api.discordStatus().then(setStatus, toastError), []);
  useEffect(() => {
    load();
    const stop = listen("discord", load);
    return () => void stop.then((unlisten) => unlisten());
  }, [load]);
  const valid = /^\d{17,20}$/.test(id) || id === "";

  return (
    <Group title="Discord">
      <SwitchRow
        setting="discord"
        title="Show what I listen to on Discord"
        text="Your Discord profile shows the song, artist and cover while music plays. Everyone who can see your profile can see it."
      />
      {on && (
        <Row title="Status" text={<span role="status">{describe(status)}</span>} />
      )}
      {on && (
        <SwitchRow
          setting="discordFirst"
          title="Stay above games"
          text="Discord puts games above music. With this on, Audify always comes first, but Discord then writes “Competing in Audify” instead of “Listening to Audify”."
        />
      )}
      {on && status && (
        <form
          className="setting-row"
          onSubmit={(event) => {
            event.preventDefault();
            if (valid) updateSettings({ discordApp: id });
          }}
        >
          <div>
            <label className="setting-title" htmlFor="discord-app">
              Application ID{status.builtIn ? " (optional)" : ""}
            </label>
            <span className="setting-text">
              {status.builtIn
                ? "Only needed to use an application of your own."
                : "Discord shows songs in the name of an application, which is free to create. Make one named Audify, then copy its Application ID here."}
              {!valid && <span className="field-problem"> An ID is a number of 17 to 20 digits.</span>}
            </span>
            <button
              type="button"
              className="quiet-button discord-portal"
              onClick={() => void openUrl(PORTAL).catch(toastError)}
            >
              <ExternalLink size={14} /> Open Discord’s developer page
            </button>
          </div>
          <div className="setting-control">
            <input
              id="discord-app"
              className="input"
              inputMode="numeric"
              autoComplete="off"
              spellCheck={false}
              placeholder="Application ID"
              value={id}
              onChange={(event) => setId(event.target.value.replace(/\D/g, ""))}
            />
            <button type="submit" className="button" disabled={!valid || id === saved}>
              Save
            </button>
          </div>
        </form>
      )}
    </Group>
  );
}
