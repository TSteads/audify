/** Keyboard combinations, written like "Ctrl+Shift+ArrowRight". */

interface KeyInfo {
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  code: string;
}

const MODIFIERS = /^(Control|Shift|Alt|Meta)(Left|Right)$/;

export function comboFromEvent(event: KeyInfo): string | null {
  if (MODIFIERS.test(event.code) || !event.code || event.metaKey) return null;
  const key = event.code.replace(/^Key|^Digit/, "");
  return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key]
    .filter(Boolean)
    .join("+");
}

const LABELS: Record<string, string> = {
  ArrowRight: "→",
  ArrowLeft: "←",
  ArrowUp: "↑",
  ArrowDown: "↓",
  Equal: "=",
  Minus: "-",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Backquote: "`",
  BracketLeft: "[",
  BracketRight: "]",
};

export function comboLabel(combo: string): string {
  return combo
    .split("+")
    .map((part) => LABELS[part] ?? part)
    .join(" + ");
}

/** Global shortcuts without a modifier would swallow normal typing. */
export function usableGlobally(combo: string): boolean {
  return /^(Ctrl|Alt)\+/.test(combo) || /^F\d+$/.test(combo);
}

/** Actions that go on while their keys are held down. */
export const REPEATS = new Set(["volumeUp", "volumeDown", "seekForward", "seekBack"]);

export const ACTION_GROUPS: { title: string; actions: { id: string; label: string }[] }[] = [
  {
    title: "Playback",
    actions: [
      { id: "playPause", label: "Play or pause" },
      { id: "next", label: "Next song" },
      { id: "previous", label: "Previous song" },
      { id: "seekForward", label: "Forward 5 seconds" },
      { id: "seekBack", label: "Back 5 seconds" },
      { id: "volumeUp", label: "Volume up" },
      { id: "volumeDown", label: "Volume down" },
      { id: "mute", label: "Mute" },
      { id: "shuffle", label: "Shuffle" },
      { id: "repeat", label: "Repeat" },
      { id: "like", label: "Like the song that is playing" },
    ],
  },
  {
    title: "Going places",
    actions: [
      { id: "search", label: "Search" },
      { id: "filter", label: "Filter the list on screen" },
      { id: "home", label: "Home" },
      { id: "library", label: "Your Library" },
      { id: "playlists", label: "Playlists" },
      { id: "artists", label: "Artists" },
      { id: "albums", label: "Albums" },
      { id: "liked", label: "Liked Songs" },
      { id: "nowPlaying", label: "The list that is playing" },
    ],
  },
  {
    title: "The window",
    actions: [
      { id: "queue", label: "Show or hide the queue" },
      { id: "sidebar", label: "Show or hide the tabs" },
      { id: "miniPlayer", label: "Mini player" },
      { id: "settings", label: "Settings" },
      { id: "shortcuts", label: "This list of shortcuts" },
    ],
  },
];

export const ACTIONS = ACTION_GROUPS.flatMap((group) => group.actions);
