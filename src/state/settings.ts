import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { create } from "zustand";

import { api } from "../lib/api";
import { currentMode, luminance, paletteOf, paletteStyles, readableOn } from "../lib/colour";
import type { AppInfo, Settings } from "../lib/types";
import { toastError } from "./ui";

interface SettingsStore {
  settings: Settings;
  info: AppInfo;
}

/** Filled in by `loadSettings` before the first render. */
export const useSettingsStore = create<SettingsStore>(() => ({
  settings: {} as Settings,
  info: { version: "", repository: null, artworkDir: "" },
}));

export function useSetting<K extends keyof Settings>(key: K): Settings[K] {
  return useSettingsStore((s) => s.settings[key]);
}

export function getSettings(): Settings {
  return useSettingsStore.getState().settings;
}

export async function loadSettings(): Promise<void> {
  const [settings, info] = await Promise.all([api.settings(), api.appInfo()]);
  useSettingsStore.setState({ settings, info });
  applyAppearance(settings);
  await listen<Settings>("settings", ({ payload }) => {
    useSettingsStore.setState({ settings: payload });
    applyAppearance(payload);
  });
  matchMedia("(prefers-color-scheme: light)").addEventListener("change", () =>
    applyAppearance(getSettings()),
  );
}

/** Applies at once and saves in the background; undone if saving fails. */
export function updateSettings(patch: Partial<Settings>): void {
  const previous = getSettings();
  const next = { ...previous, ...patch };
  useSettingsStore.setState({ settings: next });
  applyAppearance(next);
  api.updateSettings(patch).catch((error) => {
    useSettingsStore.setState({ settings: previous });
    applyAppearance(previous);
    toastError(error);
  });
}

/** Shows a change without saving it, while a colour is being picked. */
export function previewSettings(patch: Partial<Settings>): void {
  const settings = { ...getSettings(), ...patch };
  useSettingsStore.setState({ settings });
  applyAppearance(settings);
}

let appliedZoom = 1;

function applyAppearance(settings: Settings): void {
  const root = document.documentElement;
  const mode = currentMode(settings);
  const palette = paletteOf(settings, mode);
  // Shadows, scrollbars and the like follow how bright the pages really are.
  root.dataset.theme = luminance(palette.panel) > 0.3 ? "light" : "dark";
  const changed = Object.keys(mode === "light" ? settings.lightColours : settings.darkColours);
  for (const [name, value] of Object.entries(paletteStyles(palette))) {
    if (changed.length > 0) root.style.setProperty(name, value);
    else root.style.removeProperty(name);
  }
  root.dataset.density = settings.density;
  root.dataset.motion = settings.animations ? "on" : "off";
  root.style.setProperty("--accent", settings.accent);
  root.style.setProperty("--on-accent", readableOn(settings.accent));
  if (settings.zoom !== appliedZoom) {
    appliedZoom = settings.zoom;
    getCurrentWebview().setZoom(settings.zoom).catch(console.error);
  }
}
