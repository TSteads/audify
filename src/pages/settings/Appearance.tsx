import { RotateCcw, TriangleAlert } from "lucide-react";
import { type CSSProperties, useEffect, useRef, useState } from "react";

import { ColourWheel } from "../../components/ColourWheel";
import {
  contrast,
  currentMode,
  DEFAULTS,
  type Mode,
  type Palette,
  paletteOf,
  SCHEMES,
} from "../../lib/colour";
import type { ColourRole, Settings } from "../../lib/types";
import {
  previewSettings,
  updateSettings,
  useSetting,
  useSettingsStore,
} from "../../state/settings";
import { ChoiceRow, Group, Row, SwitchRow } from "./parts";

const THEMES: { value: Settings["theme"]; label: string }[] = [
  { value: "dark", label: "Dark mode" },
  { value: "light", label: "Light mode" },
  { value: "system", label: "Match Windows" },
];

const ZOOMS = [0.8, 0.9, 1, 1.1, 1.25, 1.5];

function previewStyle(palette: Palette, accent: string): CSSProperties {
  return {
    "--p-bg": palette.background,
    "--p-side": palette.sidebar,
    "--p-panel": palette.panel,
    "--p-player": palette.player,
    "--p-text": palette.text,
    "--p-accent": accent,
  } as CSSProperties;
}

/** A tiny picture of the app in the given colours. */
function Preview({ palette, accent }: { palette: Palette; accent: string }) {
  return (
    <span className="theme-preview" style={previewStyle(palette, accent)} aria-hidden>
      <i />
      <i />
      <i />
    </span>
  );
}

export function Appearance() {
  const settings = useSettingsStore((s) => s.settings);
  const { theme, zoom, accent } = settings;
  return (
    <>
      <Group title="Theme">
        <div className="theme-choices" role="radiogroup" aria-label="Theme">
          {THEMES.map(({ value, label }) => (
            <label key={value} className="theme-choice">
              <input
                type="radio"
                name="theme"
                checked={theme === value}
                onChange={() => updateSettings({ theme: value })}
              />
              {value === "system" ? (
                <span className="theme-split">
                  <Preview palette={paletteOf(settings, "dark")} accent={accent} />
                  <Preview palette={paletteOf(settings, "light")} accent={accent} />
                </span>
              ) : (
                <Preview palette={paletteOf(settings, value)} accent={accent} />
              )}
              {label}
            </label>
          ))}
        </div>
      </Group>
      <Colours />
      <Group title="Layout">
        <SwitchRow
          setting="artworkColors"
          title="Colours from artwork"
          text="Tint album, artist and playlist pages with a colour from their cover."
        />
        <ChoiceRow
          setting="density"
          title="Song lists"
          options={[
            { value: "comfortable", label: "Comfortable" },
            { value: "compact", label: "Compact" },
          ]}
        />
        <ChoiceRow
          setting="seekbar"
          title="Progress bar"
          text="The waveform shows the loud and quiet parts of a song."
          options={[
            { value: "waveform", label: "Waveform" },
            { value: "line", label: "Plain line" },
          ]}
        />
        <Row title="Text and icon size">
          <select
            className="select"
            aria-label="Text and icon size"
            value={zoom}
            onChange={(event) => updateSettings({ zoom: Number(event.target.value) })}
          >
            {ZOOMS.map((value) => (
              <option key={value} value={value}>
                {Math.round(value * 100)}%
              </option>
            ))}
          </select>
        </Row>
      </Group>
    </>
  );
}

type Role = ColourRole | "accent";

const ROLES: { id: Role; label: string; text: string }[] = [
  { id: "accent", label: "Accent", text: "Playback, main buttons and whatever is selected" },
  { id: "background", label: "Background", text: "Behind everything" },
  { id: "sidebar", label: "Sidebar", text: "Menu and playlists" },
  { id: "panel", label: "Main area", text: "Pages, queue and windows" },
  { id: "player", label: "Player", text: "The bar at the bottom" },
  { id: "controls", label: "Buttons and fields", text: "Controls and empty covers" },
  { id: "text", label: "Text", text: "Titles and main text" },
  { id: "muted", label: "Quiet text", text: "Artists, notes and icons" },
];

const same = (a: Palette, b: Palette) =>
  (Object.keys(a) as ColourRole[]).every((role) => a[role] === b[role]);

function Colours() {
  const settings = useSettingsStore((s) => s.settings);
  const theme = useSetting("theme");
  const mode: Mode = currentMode(settings);
  const palette = paletteOf(settings, mode);
  const [role, setRole] = useState<Role>("accent");
  const colour = role === "accent" ? settings.accent : palette[role];
  const key = mode === "light" ? "lightColours" : "darkColours";

  // The wheel reports every movement. Show it at once, but save only when it stops.
  const waiting = useRef<{ timer: number; patch: Partial<Settings> } | null>(null);
  const save = () => {
    if (!waiting.current) return;
    clearTimeout(waiting.current.timer);
    updateSettings(waiting.current.patch);
    waiting.current = null;
  };
  useEffect(() => save, []);

  const change = (hex: string) => {
    const patch: Partial<Settings> =
      role === "accent" ? { accent: hex } : { [key]: { ...settings[key], [role]: hex } };
    previewSettings(patch);
    if (waiting.current) clearTimeout(waiting.current.timer);
    waiting.current = { timer: window.setTimeout(save, 250), patch };
  };

  const isDefault =
    role === "accent" ? colour === SCHEMES[mode][0].accent : colour === DEFAULTS[mode][role];
  const untouched = same(palette, DEFAULTS[mode]) && settings.accent === SCHEMES[mode][0].accent;
  const hardToRead = [palette.panel, palette.sidebar, palette.player].some(
    (surface) => contrast(palette.text, surface) < 4.5 || contrast(palette.muted, surface) < 3,
  );

  return (
    <Group title={mode === "light" ? "Colours in light mode" : "Colours in dark mode"}>
      <div className="schemes" role="group" aria-label="Colour schemes">
        {SCHEMES[mode].map((scheme) => (
          <button
            key={scheme.name}
            type="button"
            className="scheme"
            aria-pressed={same(palette, scheme.colours) && settings.accent === scheme.accent}
            onClick={() => {
              save();
              updateSettings({ accent: scheme.accent, [key]: { ...scheme.colours } });
            }}
          >
            <Preview palette={scheme.colours} accent={scheme.accent} />
            {scheme.name}
          </button>
        ))}
      </div>
      <div className="colour-editor">
        <div className="colour-roles" role="radiogroup" aria-label="What to colour">
          {ROLES.map(({ id, label, text }) => (
            <button
              key={id}
              type="button"
              role="radio"
              aria-checked={role === id}
              onClick={() => {
                save();
                setRole(id);
              }}
            >
              <i style={{ background: id === "accent" ? settings.accent : palette[id] }} />
              <span>
                <strong>{label}</strong>
                <small>{text}</small>
              </span>
            </button>
          ))}
        </div>
        <div className="colour-side">
          <ColourWheel
            key={`${mode}:${role}`}
            value={colour}
            label={ROLES.find((r) => r.id === role)!.label}
            onChange={change}
          />
          <button
            type="button"
            className="quiet-button"
            disabled={isDefault}
            onClick={() => change(role === "accent" ? SCHEMES[mode][0].accent : DEFAULTS[mode][role])}
          >
            <RotateCcw size={14} /> Reset this colour
          </button>
        </div>
      </div>
      {hardToRead && (
        <p className="colour-warning" role="status">
          <TriangleAlert size={16} /> Text may be hard to read with these colours.
        </p>
      )}
      <Row
        title="Start over"
        text={
          theme === "system"
            ? "Windows decides which mode is shown. Both modes keep their own colours."
            : `Switch to ${mode === "light" ? "dark" : "light"} mode above to change its colours. Each mode keeps its own.`
        }
      >
        <button
          type="button"
          className="button small"
          disabled={untouched}
          onClick={() => {
            save();
            updateSettings({ accent: SCHEMES[mode][0].accent, [key]: {} });
          }}
        >
          Reset all colours
        </button>
      </Row>
    </Group>
  );
}
