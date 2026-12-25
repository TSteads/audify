/** Colour maths for the theme editor, and the colours of the two modes. */
import type { ColourRole, Settings } from "./types";

export interface Hsv {
  /** 0 to 360 */
  h: number;
  /** 0 to 1 */
  s: number;
  /** 0 to 1 */
  v: number;
}

export type Mode = "dark" | "light";
export type Palette = Record<ColourRole, string>;

/** The same colours as in base.css. */
export const DEFAULTS: Record<Mode, Palette> = {
  dark: {
    background: "#0b0d0f",
    sidebar: "#14171a",
    panel: "#14171a",
    player: "#0b0d0f",
    controls: "#1c2024",
    text: "#eef1f3",
    muted: "#a0a9b1",
  },
  light: {
    background: "#dfe3e6",
    sidebar: "#fbfcfc",
    panel: "#fbfcfc",
    player: "#dfe3e6",
    controls: "#eceff1",
    text: "#171b1f",
    muted: "#525c65",
  },
};

const scheme = (
  name: string,
  accent: string,
  [background, sidebar, panel, player, controls, text, muted]: string[],
) => ({
  name,
  accent,
  colours: { background, sidebar, panel, player, controls, text, muted } as Palette,
});

export const SCHEMES: Record<Mode, { name: string; accent: string; colours: Palette }[]> = {
  dark: [
    { name: "Charcoal", accent: "#5cc3ee", colours: DEFAULTS.dark },
    scheme("Black", "#e4e9ed", ["#000000", "#0a0a0a", "#0a0a0a", "#000000", "#191919", "#f2f2f2", "#a0a0a0"]),
    scheme("Midnight", "#8fa8ff", ["#090d1c", "#10162b", "#121930", "#0c1122", "#1c2542", "#eaeefc", "#9ba6c9"]),
    scheme("Forest", "#7fd39b", ["#08110d", "#0f1c16", "#111f18", "#0b1611", "#1b2d24", "#e9f3ed", "#9bb3a6"]),
    scheme("Plum", "#ee8ac0", ["#130a14", "#1d1120", "#201324", "#170d19", "#2f1e34", "#f6ecf6", "#b7a0ba"]),
    scheme("Espresso", "#f0ae62", ["#120d09", "#1c1510", "#1f1812", "#16100b", "#2e241b", "#f6efe7", "#b8a794"]),
  ],
  light: [
    { name: "Paper", accent: "#5cc3ee", colours: DEFAULTS.light },
    scheme("White", "#2f80ed", ["#f1f2f4", "#ffffff", "#ffffff", "#f1f2f4", "#eceef0", "#111315", "#565c63"]),
    scheme("Sand", "#c9793a", ["#e6ddcf", "#fbf7f0", "#fdfaf5", "#ece4d7", "#f0e8dc", "#2a221a", "#695b4b"]),
    scheme("Mint", "#1f9d74", ["#d6e6de", "#f5fbf8", "#f8fdfa", "#deece5", "#e4f0ea", "#14231c", "#4b6257"]),
    scheme("Sky", "#3b74d6", ["#d5e0ee", "#f4f8fd", "#f8fbfe", "#dde7f3", "#e3ecf6", "#141e2b", "#4b5b70"]),
    scheme("Blossom", "#cf4f86", ["#eed9e1", "#fdf5f8", "#fef9fb", "#f2e1e8", "#f6e6ed", "#2b1820", "#6f505d"]),
  ],
};

export function currentMode(settings: Settings): Mode {
  if (settings.theme !== "system") return settings.theme;
  return matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

export function paletteOf(settings: Settings, mode: Mode): Palette {
  return { ...DEFAULTS[mode], ...(mode === "light" ? settings.lightColours : settings.darkColours) };
}

/** "#abc", "abc" and "#AABBCC" all become "#aabbcc". Anything else is null. */
export function parseHex(text: string): string | null {
  const hex = text.trim().replace(/^#/, "").toLowerCase();
  if (/^[0-9a-f]{6}$/.test(hex)) return `#${hex}`;
  if (/^[0-9a-f]{3}$/.test(hex)) return `#${[...hex].map((c) => c + c).join("")}`;
  return null;
}

const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

export function toHsv(hex: string): Hsv {
  const [r, g, b] = channels(hex);
  const v = Math.max(r, g, b);
  const range = v - Math.min(r, g, b);
  let h = 0;
  if (range > 0) {
    if (v === r) h = ((g - b) / range) % 6;
    else if (v === g) h = (b - r) / range + 2;
    else h = (r - g) / range + 4;
  }
  return { h: (h * 60 + 360) % 360, s: v === 0 ? 0 : range / v, v };
}

export function toHex({ h, s, v }: Hsv): string {
  const channel = (n: number) => {
    const k = (n + h / 60) % 6;
    return Math.round((v - v * s * Math.max(0, Math.min(k, 4 - k, 1))) * 255);
  };
  return `#${[5, 3, 1].map((n) => channel(n).toString(16).padStart(2, "0")).join("")}`;
}

/** Brightness as the eye sees it, from 0 to 1. */
export function luminance(hex: string): number {
  const [r, g, b] = channels(hex).map((c) =>
    c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4,
  );
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** From 1, the same, to 21, black on white. Text needs about 4.5. */
export function contrast(a: string, b: string): number {
  const [low, high] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
}

/** Black or white, whichever reads better on the given colour. */
export function readableOn(hex: string): string {
  return luminance(hex) > 0.24 ? "#0b0d0f" : "#ffffff";
}

/** The style properties for a palette, with everything that follows from it. */
export function paletteStyles(palette: Palette): Record<string, string> {
  const { background, sidebar, panel, player, controls, text, muted } = palette;
  const mix = (a: string, share: number, b: string) => `color-mix(in srgb, ${a} ${share}%, ${b})`;
  return {
    "--bg": background,
    "--sidebar": sidebar,
    "--panel": panel,
    "--player": player,
    "--raised": controls,
    "--raised-hover": mix(controls, 92, text),
    "--menu": mix(panel, 94, text),
    "--text": text,
    "--dim": muted,
    "--faint": mix(muted, 76, panel),
    "--hover": mix(text, 6, "transparent"),
    "--pressed": mix(text, 10, "transparent"),
    "--line": mix(text, 9, "transparent"),
    "--track": mix(text, 17, "transparent"),
  };
}
