import { open, save } from "@tauri-apps/plugin-dialog";
import { Download, Save, Trash2, Upload } from "lucide-react";
import { useState } from "react";

import { IconButton } from "../../components/controls";
import { api } from "../../lib/api";
import { count, fileSize } from "../../lib/format";
import type { Profile } from "../../lib/types";
import { useQuery } from "../../state/library";
import { attempt, openDialog, toast, toastError } from "../../state/ui";
import { Group, Row } from "./parts";

const FILES = [{ name: "Audify profile", extensions: ["audify"] }];

const day = (ms: number, time = false) =>
  new Date(ms).toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
    ...(time && { hour: "2-digit", minute: "2-digit" }),
  });

const contents = (profile: Profile) =>
  [
    day(profile.savedAt, true),
    count(profile.songs, "song"),
    count(profile.playlists, "playlist"),
    fileSize(profile.size),
  ].join(" · ");

function use(profile: Profile, done: () => void) {
  openDialog({
    type: "confirm",
    title: `Use “${profile.name}”?`,
    text: `It has ${count(profile.songs, "song")}, ${count(profile.playlists, "playlist")} and ${count(profile.liked, "liked song")} from ${day(profile.savedAt)}. They replace what is in Audify now, along with all settings, and Audify restarts. How things are now is saved as a profile first, so you can go back.`,
    confirm: "Use profile",
    option: "Only use its settings, and keep my library",
    run: async (onlySettings) => {
      await api.useProfile(profile.path, onlySettings);
      toast(`The settings of “${profile.name}” are in use`);
      done();
    },
  });
}

export function Profiles() {
  const [version, setVersion] = useState(0);
  const { data: saved, error } = useQuery(`profiles:${version}`, api.profiles, []);
  // Keeps showing the old list while a new one loads.
  const [shown, setShown] = useState(saved);
  if (saved && saved !== shown) setShown(saved);
  const [busy, setBusy] = useState<"save" | "export" | null>(null);
  const reload = () => setVersion((v) => v + 1);

  const keep = () =>
    openDialog({
      type: "prompt",
      title: "Save a profile",
      label: "Name",
      value: `Profile of ${day(Date.now())}`,
      confirm: "Save",
      run: async (name) => {
        setBusy("save");
        try {
          const profile = await api.saveProfile(name);
          reload();
          toast(`“${profile.name}” is saved`);
        } finally {
          setBusy(null);
        }
      },
    });

  const exportAll = async () => {
    try {
      const date = new Date().toISOString().slice(0, 10);
      const path = await save({
        title: "Export profile",
        defaultPath: `Audify profile ${date}.audify`,
        filters: FILES,
      });
      if (!path) return;
      setBusy("export");
      const profile = await api.exportProfile(path);
      toast(`Exported ${count(profile.songs, "song")} and ${count(profile.playlists, "playlist")}`, {
        action: {
          label: "Show file",
          run: () => void attempt(api.revealInExplorer(profile.path)),
        },
      });
    } catch (error) {
      toastError(error);
    } finally {
      setBusy(null);
    }
  };

  const importOne = async () => {
    try {
      const path = await open({ title: "Import profile", filters: FILES });
      if (path) use(await api.readProfile(path), reload);
    } catch (error) {
      toastError(error);
    }
  };

  const remove = (profile: Profile) =>
    openDialog({
      type: "confirm",
      title: `Delete “${profile.name}”?`,
      text: "This profile can then no longer be used. What is in Audify now stays as it is.",
      confirm: "Delete",
      danger: true,
      run: async () => {
        await api.deleteProfile(profile.path);
        reload();
      },
    });

  return (
    <>
      <p className="settings-summary">
        A profile keeps everything you did in Audify: settings, colours, layout, shortcuts, songs,
        playlists, likes, play counts, history and covers. Music files and sign-ins are not part of
        it.
      </p>
      <Group title="This profile">
        <Row title="Save in Audify" text="Keeps how things are now, to go back to later.">
          <button type="button" className="button small" disabled={busy !== null} onClick={keep}>
            <Save size={15} /> {busy === "save" ? "Saving…" : "Save…"}
          </button>
        </Row>
        <Row
          title="Export to a file"
          text="For another PC, or to keep somewhere safe. It has your listening history, so only share it with people you trust."
        >
          <button
            type="button"
            className="button small"
            disabled={busy !== null}
            onClick={() => void exportAll()}
          >
            <Upload size={15} /> {busy === "export" ? "Exporting…" : "Export…"}
          </button>
        </Row>
        <Row
          title="Import from a file"
          text="Shows what is in it first. You can also take over only its settings."
        >
          <button type="button" className="button small" onClick={() => void importOne()}>
            <Download size={15} /> Import…
          </button>
        </Row>
      </Group>
      <Group title="Saved in Audify">
        {error && <Row title="The profiles could not be loaded" text={error} />}
        {shown?.length === 0 && (
          <Row
            title="No profiles yet"
            text="Audify also saves one by itself before you use another. It keeps the last five of those."
          />
        )}
        {shown?.map((profile) => (
          <Row key={profile.path} title={profile.name} text={contents(profile)}>
            <button
              type="button"
              className="button small"
              aria-label={`Use ${profile.name}`}
              onClick={() => use(profile, reload)}
            >
              Use
            </button>
            <IconButton
              icon={Trash2}
              size={16}
              label={`Delete ${profile.name}`}
              onClick={() => remove(profile)}
            />
          </Row>
        ))}
      </Group>
    </>
  );
}
