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

export const ACTIONS: { id: string; label: string }[] = [
  { id: "playPause", label: "Play or pause" },
  { id: "next", label: "Next track" },
  { id: "previous", label: "Previous track" },
  { id: "volumeUp", label: "Volume up" },
  { id: "volumeDown", label: "Volume down" },
  { id: "mute", label: "Mute" },
  { id: "like", label: "Like current song" },
  { id: "shuffle", label: "Toggle shuffle" },
  { id: "repeat", label: "Change repeat mode" },
  { id: "search", label: "Search" },
  { id: "queue", label: "Show or hide the queue" },
  { id: "miniPlayer", label: "Mini player" },
];
