import { useEffect, useState } from "react";

import { api } from "../../lib/api";
import { updateSettings, useSetting } from "../../state/settings";
import { Row, SwitchRow } from "./parts";

/** The same bands and range as `audio/equaliser.rs`. */
const FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const RANGE = 12;
const FLAT = FREQUENCIES.map(() => 0);

const PRESETS: { name: string; bands: number[] }[] = [
  { name: "Flat", bands: FLAT },
  { name: "Bass boost", bands: [6, 5.5, 4.5, 2.5, 0.5, 0, 0, 0, 0, 0] },
  { name: "Less bass", bands: [-6, -5, -4, -2, 0, 0, 0, 0, 0, 0] },
  { name: "Treble boost", bands: [0, 0, 0, 0, 0, 0.5, 2, 3.5, 5, 6] },
  { name: "Electronic", bands: [4.5, 4, 1.5, 0, -1.5, 1, 0.5, 1.5, 4, 4.5] },
  { name: "Hip-hop", bands: [5, 4, 1.5, 3, -1, -1, 1, -0.5, 1.5, 2.5] },
  { name: "Pop", bands: [-1.5, -1, 0, 2, 4, 4, 2, 0, -1, -1.5] },
  { name: "Rock", bands: [5, 4, 3, 1.5, -0.5, -1, 0.5, 2.5, 3.5, 4.5] },
  { name: "Acoustic", bands: [4, 3.5, 2.5, 1, 1.5, 1.5, 2.5, 3, 2.5, 1.5] },
  { name: "Classical", bands: [4, 3, 2, 1.5, -1, -1, 0, 1.5, 2.5, 3.5] },
  { name: "Voices", bands: [-4, -3, -1.5, 0.5, 3, 4, 3.5, 2, 0, -2] },
  { name: "Quiet listening", bands: [6, 4.5, 1.5, 0, -1, 0, 1, 2.5, 4.5, 5] },
];

const isSame = (a: number[], b: number[]) => a.every((value, i) => value === b[i]);
const hertz = (value: number) => (value < 1000 ? `${value}` : `${value / 1000}k`);
const spoken = (value: number) => (value < 1000 ? `${value} hertz` : `${value / 1000} kilohertz`);
const decibels = (value: number) =>
  value === 0 ? "0" : `${value > 0 ? "+" : "−"}${Math.abs(value).toLocaleString()}`;

export function Equaliser() {
  const on = useSetting("equaliser");
  const saved = useSetting("equaliserBands");
  const [bands, setBands] = useState(saved);
  useEffect(() => setBands(saved), [saved]);
  const preset = PRESETS.findIndex((p) => isSame(p.bands, bands));

  // Heard at once, and saved when the slider is let go.
  const change = (index: number, value: number) => {
    const next = bands.map((old, i) => (i === index ? value : old));
    setBands(next);
    void api.previewEqualiser(next);
    return next;
  };
  const save = () => !isSame(bands, saved) && updateSettings({ equaliserBands: bands });

  return (
    <>
      <SwitchRow
        setting="equaliser"
        title="Equaliser"
        text="Works for the music files on this PC. Spotify, SoundCloud and YouTube play their songs in their own players, which Audify cannot change."
      />
      {on && (
        <>
          <Row title="Preset">
            <select
              className="select"
              aria-label="Equaliser preset"
              value={preset}
              onChange={(event) =>
                updateSettings({ equaliserBands: PRESETS[Number(event.target.value)].bands })
              }
            >
              {preset < 0 && <option value={-1}>My own</option>}
              {PRESETS.map((option, i) => (
                <option key={option.name} value={i}>
                  {option.name}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="button small"
              disabled={isSame(bands, FLAT)}
              onClick={() => updateSettings({ equaliserBands: FLAT })}
            >
              Reset
            </button>
          </Row>
          <div className="equaliser-bands" role="group" aria-label="Equaliser">
            {FREQUENCIES.map((frequency, i) => (
              <div key={frequency} className="equaliser-band">
                <output>{decibels(bands[i])}</output>
                <input
                  type="range"
                  aria-label={spoken(frequency)}
                  aria-valuetext={`${decibels(bands[i])} decibels`}
                  title="Double-click for 0"
                  min={-RANGE}
                  max={RANGE}
                  step={0.5}
                  value={bands[i]}
                  style={{ "--fill": `${((bands[i] + RANGE) / (2 * RANGE)) * 100}%` } as React.CSSProperties}
                  onChange={(event) => change(i, Number(event.target.value))}
                  onPointerUp={save}
                  onKeyUp={save}
                  onBlur={save}
                  onDoubleClick={() => updateSettings({ equaliserBands: change(i, 0) })}
                />
                <span>{hertz(frequency)}</span>
              </div>
            ))}
          </div>
        </>
      )}
    </>
  );
}
