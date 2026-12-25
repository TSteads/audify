/** Keyboard shortcuts that work while the app has the focus. */
import { listen } from "@tauri-apps/api/event";

import { api } from "../lib/api";
import { comboFromEvent } from "../lib/shortcuts";
import { currentRoute, goBack, goForward, navigate } from "./nav";
import { player } from "./player";
import { getSettings } from "./settings";
import { attempt, requestSearchFocus, toggleQueue, useUi } from "./ui";

const actions: Record<string, () => void> = {
  playPause: player.toggle,
  next: player.next,
  previous: player.previous,
  volumeUp: () => player.changeVolume(0.05),
  volumeDown: () => player.changeVolume(-0.05),
  mute: player.toggleMute,
  like: player.toggleLike,
  shuffle: player.toggleShuffle,
  repeat: player.cycleRepeat,
  miniPlayer: () => void attempt(api.toggleMini()),
  search: () => {
    if (currentRoute().page !== "search") navigate({ page: "search", query: "" });
    requestSearchFocus();
  },
  queue: toggleQueue,
};

/** Browser features that make no sense in a music player. */
const BLOCKED = new Set([
  "F5", "F7", "Ctrl+R", "Ctrl+Shift+R", "Ctrl+F", "Ctrl+G", "Ctrl+P", "Ctrl+J", "Ctrl+U", "Ctrl+S",
  "Ctrl+Equal", "Ctrl+Minus", "Ctrl+0",
]);

export function startShortcuts(isMini: boolean): void {
  window.addEventListener("keydown", (event) => {
    const combo = comboFromEvent(event);
    if (!combo) return;
    if (BLOCKED.has(combo)) event.preventDefault();

    const target = event.target as HTMLElement;
    const typing = target.closest("input:not([type=checkbox], [type=radio]), textarea, select");
    const plain = !event.ctrlKey && !event.altKey;
    if (typing && plain) return;
    // Space and Enter still press a button reached with the Tab key.
    if (plain && target.matches("button:focus-visible, [role=switch]:focus-visible")) return;
    if (useUi.getState().dialog) return;

    const { shortcuts } = getSettings();
    const action = Object.keys(shortcuts).find((id) => shortcuts[id].app === combo);
    if (action && actions[action] && !(isMini && (action === "search" || action === "queue"))) {
      event.preventDefault();
      if (!event.repeat || action.startsWith("volume")) actions[action]();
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
