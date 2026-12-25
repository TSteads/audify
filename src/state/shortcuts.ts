/** Keyboard shortcuts that work while the app has the focus. */
import { listen } from "@tauri-apps/api/event";

import { api } from "../lib/api";
import { comboFromEvent, REPEATS } from "../lib/shortcuts";
import { currentRoute, goBack, goForward, navigate, type Route, routeOfKey } from "./nav";
import { player, usePlayer } from "./player";
import { getSettings, updateSettings } from "./settings";
import { attempt, requestSearchFocus, toggleQueue, useUi } from "./ui";

const search = () => {
  if (currentRoute().page !== "search") navigate({ page: "search", query: "" });
  requestSearchFocus();
};

const filter = () => {
  const field = document.querySelector<HTMLInputElement>(".content .filter-field input");
  if (!field) return search();
  field.focus();
  field.select();
};

const nowPlaying = () => {
  const { context, track } = usePlayer.getState();
  const route = context && routeOfKey(context.key);
  if (route) navigate(route);
  else if (track && !useUi.getState().queueOpen) toggleQueue();
};

const go = (route: Route) => () => navigate(route);

const actions: Record<string, () => void> = {
  playPause: player.toggle,
  next: player.next,
  previous: player.previous,
  seekForward: () => player.seekBy(5),
  seekBack: () => player.seekBy(-5),
  volumeUp: () => player.changeVolume(0.05),
  volumeDown: () => player.changeVolume(-0.05),
  mute: player.toggleMute,
  like: player.toggleLike,
  shuffle: player.toggleShuffle,
  repeat: player.cycleRepeat,
  miniPlayer: () => void attempt(api.toggleMini()),
  search,
  filter,
  nowPlaying,
  home: go({ page: "home" }),
  library: go({ page: "library", tab: "songs" }),
  playlists: go({ page: "playlists" }),
  artists: go({ page: "library", tab: "artists" }),
  albums: go({ page: "library", tab: "albums" }),
  liked: go({ page: "liked" }),
  settings: go({ page: "settings", tab: "appearance" }),
  shortcuts: go({ page: "settings", tab: "keyboard" }),
  sidebar: () => updateSettings({ sidebarOpen: !getSettings().sidebarOpen }),
  queue: toggleQueue,
};

/** The mini player has no pages or panels. */
const IN_MINI = new Set([
  "playPause", "next", "previous", "seekForward", "seekBack", "volumeUp", "volumeDown", "mute",
  "like", "shuffle", "repeat", "miniPlayer",
]);

/** Browser features that make no sense in a music player. */
const BLOCKED = new Set([
  "F5", "F7", "Ctrl+R", "Ctrl+Shift+R", "Ctrl+F", "Ctrl+G", "Ctrl+P", "Ctrl+J", "Ctrl+U", "Ctrl+S",
  "Ctrl+Equal", "Ctrl+Minus", "Ctrl+0",
]);

export function startShortcuts(isMini: boolean): void {
  window.addEventListener("keydown", (event) => {
    const combo = comboFromEvent(event);
    // Something on the page has already used the key.
    if (!combo || event.defaultPrevented) return;
    if (BLOCKED.has(combo)) event.preventDefault();

    const target = event.target as HTMLElement;
    const typing = target.closest("input:not([type=checkbox], [type=radio]), textarea, select");
    const plain = !event.ctrlKey && !event.altKey;
    // Text fields need their own keys, also those that move by a word.
    if (typing && (plain || (event.ctrlKey && event.code.startsWith("Arrow")))) return;
    // Space and Enter still press a button reached with the Tab key.
    if (/^(Space|Enter)$/.test(event.code) && target.matches("button:focus-visible, [role=switch]:focus-visible")) return;
    if (useUi.getState().dialog) return;

    const { shortcuts } = getSettings();
    const action = Object.keys(shortcuts).find((id) => shortcuts[id].app === combo);
    if (action && actions[action] && (!isMini || IN_MINI.has(action))) {
      event.preventDefault();
      if (!event.repeat || REPEATS.has(action)) actions[action]();
    } else if (combo === "Alt+ArrowLeft") {
      goBack();
    } else if (combo === "Alt+ArrowRight") {
      goForward();
    }
  });

  // The back and forward buttons on the side of a mouse.
  window.addEventListener("mouseup", (event) => {
    if (event.button === 3) goBack();
    if (event.button === 4) goForward();
  });
  window.addEventListener("contextmenu", (event) => {
    if (!(event.target as Element).closest("input, textarea")) event.preventDefault();
  });

  // Global shortcuts that need this window.
  if (!isMini) void listen<string>("action", ({ payload }) => actions[payload]?.());
}
