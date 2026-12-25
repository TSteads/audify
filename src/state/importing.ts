/** Starting imports, following their progress, and reporting the outcome. */
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";

import { api } from "../lib/api";
import { count } from "../lib/format";
import type { ImportProgress, ImportSummary } from "../lib/types";
import { review } from "./imports";
import { currentRoute, navigate } from "./nav";
import { getSettings } from "./settings";
import { attempt, openDialog, toast, toastError, useUi } from "./ui";

export const AUDIO_EXTENSIONS = [
  "mp3", "flac", "wav", "ogg", "oga", "m4a", "m4b", "aac", "alac", "aif", "aiff", "caf", "mp2",
];
const IMAGE_EXTENSIONS = ["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/** Set when the user asked for the rescan, so quiet results are reported too. */
let rescanRequested = false;

const looksLikeFolder = (path: string) => !/\.[a-z0-9]{2,5}$/i.test(path);

export async function startImporting(): Promise<void> {
  await listen<ImportProgress>("import-progress", ({ payload }) =>
    useUi.setState({ importing: payload }),
  );
  await listen<ImportSummary>("import-finished", ({ payload }) => {
    useUi.setState({ importing: null });
    report(payload);
  });
  await listen<string>("problem", ({ payload }) => toast(payload, { tone: "error" }));
  useUi.setState({ importing: await api.importProgress() });

  await getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === "enter") useUi.setState({ fileDrop: payload.paths.length > 0 });
    if (payload.type === "leave") useUi.setState({ fileDrop: false });
    if (payload.type === "drop") {
      useUi.setState({ fileDrop: false });
      if (payload.paths.length > 0) importPaths(payload.paths, payload.paths.some(looksLikeFolder));
    }
  });
}

/** Songs go to the playlist that is on screen, unless the user changes that. */
function openPlaylist(): number | null {
  const route = currentRoute();
  return route.page === "playlist" ? route.id : null;
}

/** For dropped files: imports right away, or first asks how. */
export function importPaths(paths: string[], hasFolder: boolean): void {
  const playlist = openPlaylist();
  const { importMode } = getSettings();
  if (importMode === "ask") {
    openDialog({ type: "import", paths, hasFolder, playlist });
  } else {
    // Folders kept in place are watched, so songs added later show up as well.
    void attempt(api.importPaths(paths, importMode === "copy", playlist, hasFolder));
  }
}

export async function pickFiles(): Promise<void> {
  try {
    const paths = await open({
      multiple: true,
      title: "Import music",
      filters: [{ name: "Music", extensions: AUDIO_EXTENSIONS }],
    });
    if (paths?.length) await review(api.importReadFiles("files", paths, { playlist: openPlaylist() }));
  } catch (error) {
    toastError(error);
  }
}

export async function pickFolders(): Promise<void> {
  try {
    const paths = await open({ multiple: true, directory: true, title: "Import folders" });
    if (paths?.length) await review(api.importReadFiles("folder", paths, { playlist: openPlaylist() }));
  } catch (error) {
    toastError(error);
  }
}

/** Lets the user choose a picture and makes it available for previewing. */
export async function pickImage(): Promise<string | null> {
  try {
    const path = await open({
      title: "Choose artwork",
      filters: [{ name: "Images", extensions: IMAGE_EXTENSIONS }],
    });
    if (!path) return null;
    await api.allowPreview(path);
    return path;
  } catch (error) {
    toastError(error);
    return null;
  }
}

export function requestRescan(): void {
  rescanRequested = true;
  void attempt(api.rescan());
}

function report(summary: ImportSummary): void {
  const quiet = summary.rescan && !rescanRequested;
  if (summary.rescan) rescanRequested = false;
  if (summary.error) {
    toast(`Importing stopped: ${summary.error}`, { tone: "error" });
    return;
  }

  const parts: string[] = [];
  if (summary.added) parts.push(`${count(summary.added, "song")} added`);
  if (summary.updated) parts.push(`${count(summary.updated, "song")} updated`);
  if (summary.relinked) parts.push(`${count(summary.relinked, "missing song")} found again`);
  if (summary.newlyMissing) parts.push(`${count(summary.newlyMissing, "file")} missing`);
  if (!summary.rescan && summary.duplicateCount) {
    parts.push(`${count(summary.duplicateCount, "duplicate")} skipped`);
  }
  if (summary.failedCount && !quiet) {
    parts.push(`${count(summary.failedCount, "file")} could not be read`);
  }
  if (summary.cancelled) parts.push("stopped early");
  if (parts.length === 0) {
    if (!quiet) toast(summary.rescan ? "Your library is up to date" : "No music was found there");
    return;
  }
  const { batchId } = summary;
  const text = parts.join(", ");
  toast(text[0].toUpperCase() + text.slice(1), {
    action: batchId
      ? { label: "Details", run: () => navigate({ page: "importBatch", id: batchId }) }
      : undefined,
  });
}
