import "@fontsource-variable/hanken-grotesk/index.css";
import "./styles/base.css";
import "./styles/shell.css";
import "./styles/pages.css";
import "./styles/import.css";
import "./styles/overlays.css";
import "./styles/wrapped.css";

import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { api } from "./lib/api";
import { MiniPlayer } from "./MiniPlayer";
import { startImporting } from "./state/importing";
import { startImports } from "./state/imports";
import { startLibrary } from "./state/library";
import { openStartPage } from "./state/nav";
import { startPlayer } from "./state/player";
import { getSettings, loadSettings } from "./state/settings";
import { startShortcuts } from "./state/shortcuts";
import { errorText } from "./state/ui";

const root = createRoot(document.getElementById("root")!);
const isMini = getCurrentWindow().label === "mini";

async function start(): Promise<void> {
  await loadSettings();
  await startPlayer();
  startShortcuts(isMini);
  if (!isMini) {
    openStartPage(getSettings().startPage);
    await Promise.all([startLibrary(), startImporting(), startImports()]);
  }
  root.render(
    <StrictMode>
      <ErrorBoundary>{isMini ? <MiniPlayer /> : <App />}</ErrorBoundary>
    </StrictMode>,
  );
}

start()
  .catch((error) => {
    console.error(error);
    root.render(
      <div className="fatal">
        <h1>Audify could not start</h1>
        <p>{errorText(error)}</p>
        <button type="button" className="button primary" onClick={() => location.reload()}>
          Try again
        </button>
      </div>,
    );
  })
  // Show the window only now, so it never appears empty.
  .finally(() => {
    if (!isMini) requestAnimationFrame(() => setTimeout(() => void api.appReady(), 30));
  });
