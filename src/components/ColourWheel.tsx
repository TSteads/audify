/** A colour wheel with a brightness slider, a hex field and a screen picker. */
import { Pipette } from "lucide-react";
import { type CSSProperties, useEffect, useRef, useState } from "react";

import { type Hsv, parseHex, toHex, toHsv } from "../lib/colour";
import { IconButton } from "./controls";

interface EyeDropper {
  open(): Promise<{ sRGBHex: string }>;
}

declare global {
  interface Window {
    EyeDropper?: new () => EyeDropper;
  }
}

export function ColourWheel({
  value,
  label,
  onChange,
}: {
  value: string;
  label: string;
  onChange: (hex: string) => void;
}) {
  // Kept here as well, because grey has no hue and black no saturation.
  const [hsv, setHsv] = useState<Hsv>(() => toHsv(value));
  const [text, setText] = useState(value);
  const wheel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setHsv((current) => (toHex(current) === value ? current : toHsv(value)));
    setText((current) => (parseHex(current) === value ? current : value));
  }, [value]);

  const change = (next: Hsv) => {
    setHsv(next);
    const hex = toHex(next);
    setText(hex);
    onChange(hex);
  };

  const pick = (event: React.PointerEvent) => {
    const box = wheel.current!.getBoundingClientRect();
    const radius = box.width / 2;
    const x = event.clientX - box.left - radius;
    const y = event.clientY - box.top - radius;
    change({
      h: ((Math.atan2(y, x) * 180) / Math.PI + 90 + 360) % 360,
      s: Math.min(1, Math.hypot(x, y) / radius),
      // From black, the wheel would otherwise seem to do nothing.
      v: hsv.v < 0.05 ? 1 : hsv.v,
    });
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    const step = event.shiftKey ? 10 : 2;
    const moves: Record<string, Partial<Hsv>> = {
      ArrowLeft: { h: (hsv.h - step + 360) % 360 },
      ArrowRight: { h: (hsv.h + step) % 360 },
      ArrowUp: { s: Math.min(1, hsv.s + step / 100) },
      ArrowDown: { s: Math.max(0, hsv.s - step / 100) },
    };
    if (!moves[event.key]) return;
    event.preventDefault();
    change({ ...hsv, ...moves[event.key] });
  };

  const angle = ((hsv.h - 90) * Math.PI) / 180;
  const pure = toHex({ ...hsv, v: 1 });
  return (
    <div className="colour-picker">
      <div
        ref={wheel}
        className="colour-wheel"
        role="slider"
        tabIndex={0}
        aria-label={`${label}: hue and saturation`}
        aria-valuemin={0}
        aria-valuemax={360}
        aria-valuenow={Math.round(hsv.h)}
        aria-valuetext={`Hue ${Math.round(hsv.h)}, saturation ${Math.round(hsv.s * 100)}%`}
        style={{ "--shade": 1 - hsv.v } as CSSProperties}
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture(event.pointerId);
          pick(event);
        }}
        onPointerMove={(event) => event.buttons === 1 && pick(event)}
        onKeyDown={onKeyDown}
      >
        <i
          style={{
            left: `${50 + Math.cos(angle) * hsv.s * 50}%`,
            top: `${50 + Math.sin(angle) * hsv.s * 50}%`,
            background: toHex(hsv),
          }}
        />
      </div>
      <label className="colour-brightness">
        <span>Brightness</span>
        <input
          type="range"
          min={0}
          max={100}
          value={Math.round(hsv.v * 100)}
          aria-label={`${label}: brightness`}
          style={{ background: `linear-gradient(to right, #000, ${pure})` }}
          onChange={(event) => change({ ...hsv, v: Number(event.target.value) / 100 })}
        />
      </label>
      <div className="colour-code">
        <span style={{ background: value }} />
        <input
          value={text}
          maxLength={7}
          spellCheck={false}
          aria-label={`${label}: colour code`}
          aria-invalid={parseHex(text) === null}
          onChange={(event) => {
            setText(event.target.value);
            const hex = parseHex(event.target.value);
            if (hex) onChange(hex);
          }}
          onBlur={() => setText(value)}
        />
        {window.EyeDropper && (
          <IconButton
            icon={Pipette}
            size={16}
            label="Pick a colour from the screen"
            onClick={() => {
              new window.EyeDropper!().open().then(
                ({ sRGBHex }) => onChange(sRGBHex),
                () => {}, // Cancelled with Escape.
              );
            }}
          />
        )}
      </div>
    </div>
  );
}
