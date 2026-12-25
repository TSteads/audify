import { open } from "@tauri-apps/plugin-dialog";
import { FolderPlus, FolderSearch, RefreshCw, X } from "lucide-react";
import { useEffect, useState } from "react";

import { IconButton } from "../../components/controls";
import { api } from "../../lib/api";
import { count, fileSize, length, relativeDate } from "../../lib/format";
import type { MusicFolder } from "../../lib/types";
import { requestRescan } from "../../state/importing";
import { useQuery } from "../../state/library";
import { navigate } from "../../state/nav";
import { updateSettings, useSetting } from "../../state/settings";
import { attempt, openDialog, toastError, useUi } from "../../state/ui";
import { ChoiceRow, Group, Row, SwitchRow } from "./parts";

async function pickFolder(title: string): Promise<string | null> {
  try {
    return await open({ directory: true, title });
  } catch (error) {
    toastError(error);
    return null;
  }
}

export function LibrarySettings() {
  const { data: stats } = useQuery("stats", api.stats, ["tracks"]);
  const libraryPath = useSetting("libraryPath");
  const artworkSize = useSetting("artworkSize");
  return (
    <>
      {stats && stats.tracks > 0 && (
        <p className="settings-summary">
          {count(stats.tracks, "song")}, {length(stats.duration)}, {fileSize(stats.size)}
          {stats.missing > 0 && (
            <button type="button" className="quiet-button" onClick={() => navigate({ page: "missing" })}>
              {count(stats.missing, "missing file")}
            </button>
          )}
        </p>
      )}

      <Group title="Importing">
        <ChoiceRow
          setting="importMode"
          title="When importing music"
          options={[
            { value: "ask", label: "Ask every time" },
            { value: "copy", label: "Copy into my library" },
            { value: "reference", label: "Leave files where they are" },
          ]}
        />
        <Row
          title="Library folder"
          text={
            <>
              <span className="path">{libraryPath}</span>
              New copies go here. Songs you already imported stay where they are.
            </>
          }
        >
          <button
            type="button"
            className="button small"
            onClick={() =>
              void pickFolder("Choose the library folder").then(
                (path) => path && updateSettings({ libraryPath: path }),
              )
            }
          >
            Change
          </button>
        </Row>
        <ChoiceRow
          setting="duplicates"
          title="Skip duplicates"
          options={[
            { value: "exact", label: "Identical files" },
            { value: "similar", label: "Same title, artist and length" },
            { value: "off", label: "Import everything" },
          ]}
        />
      </Group>

      <MusicFolders />

      <Group title="Song details">
        <SwitchRow
          setting="inferFromFilename"
          title="Read details from file names"
          text="For files without tags, “Artist - Title.mp3” fills in both."
        />
        <ChoiceRow
          setting="writeTags"
          title="Save my edits into the audio files"
          text="Edits always show in Audify. Saving them in the file lets other players see them."
          options={[
            { value: "never", label: "Never" },
            { value: "managed", label: "Only Audify’s own copies" },
            { value: "all", label: "All files, also my originals" },
          ]}
        />
      </Group>

      <Group title="Artwork">
        <SwitchRow
          setting="folderArtwork"
          title="Use pictures next to the songs"
          text="Looks for cover.jpg, folder.jpg and similar when a file has no artwork of its own."
        />
        <Row title="Stored size" text="Applies to artwork added from now on.">
          <select
            className="select"
            aria-label="Stored artwork size"
            value={artworkSize}
            onChange={(event) => updateSettings({ artworkSize: Number(event.target.value) })}
          >
            <option value={500}>Small, 500 px</option>
            <option value={800}>Medium, 800 px</option>
            <option value={1400}>Large, 1400 px</option>
          </select>
        </Row>
      </Group>
    </>
  );
}

function MusicFolders() {
  const scanning = useUi((s) => s.importing !== null);
  const [folders, setFolders] = useState<MusicFolder[]>([]);
  const load = () => void api.musicFolders().then(setFolders, toastError);
  // Also when a scan ends, as that changes the numbers.
  useEffect(load, [scanning]);

  const add = async () => {
    const path = await pickFolder("Choose a music folder");
    if (path && (await attempt(api.addMusicFolder(path)))) load();
  };
  const remove = (folder: MusicFolder) =>
    openDialog({
      type: "confirm",
      title: "Stop watching this folder?",
      text: `Audify will no longer look for new songs in ${folder.path}. Nothing in the folder is changed or deleted.`,
      confirm: "Stop watching",
      option:
        folder.trackCount > 0
          ? `Also take its ${count(folder.trackCount, "song")} out of my library`
          : undefined,
      run: async (removeSongs) => {
        await api.removeMusicFolder(folder.id, removeSongs);
        load();
      },
    });

  return (
    <Group title="Music folders">
      {folders.map((folder) => (
        <Row
          key={folder.id}
          title={folder.path}
          text={
            !folder.available
              ? "This folder cannot be reached right now."
              : `${count(folder.trackCount, "song")}${
                  folder.lastScanAt ? `, checked ${relativeDate(folder.lastScanAt).toLowerCase()}` : ""
                }`
          }
        >
          <IconButton
            icon={FolderSearch}
            size={17}
            label="Show in Explorer"
            disabled={!folder.available}
            onClick={() => void attempt(api.revealInExplorer(folder.path))}
          />
          <IconButton icon={X} size={17} label="Stop watching" onClick={() => remove(folder)} />
        </Row>
      ))}
      <Row
        title={folders.length ? "Check for changes" : "No folders are being watched"}
        text="Songs in these folders stay where they are and appear in your library by themselves."
      >
        {folders.length > 0 && (
          <button type="button" className="button small" disabled={scanning} onClick={requestRescan}>
            <RefreshCw size={15} /> Rescan
          </button>
        )}
        <button type="button" className="button small" onClick={() => void add()}>
          <FolderPlus size={15} /> Add folder
        </button>
      </Row>
      <ChoiceRow
        setting="autoScan"
        title="Check automatically"
        options={[
          { value: "off", label: "Never" },
          { value: "startup", label: "When Audify starts" },
          { value: "periodic", label: "At start and every 15 minutes" },
        ]}
      />
    </Group>
  );
}
