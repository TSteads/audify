import { useEffect, useRef, useState } from "react";

import { api } from "../lib/api";
import { time } from "../lib/format";
import { player, usePlayer, usePosition } from "../state/player";
import { useSetting } from "../state/settings";

/** The loudness outline of the current song, once it has been worked out. */
function useWaveform(trackId: number | undefined, enabled: boolean): number[] | null {
  const [result, setResult] = useState<{ id: number; peaks: number[] } | null>(null);
  useEffect(() => {
    if (!trackId || !enabled) return;
    let active = true;
    // Skipping quickly through songs should not start a computation for each.
    const timer = setTimeout(() => {
      api.waveform(trackId).then(
        (peaks) => active && setResult({ id: trackId, peaks }),
        () => {}, // The plain line stays; playback errors are reported elsewhere.
      );
    }, 250);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [trackId, enabled]);
  return result && result.id === trackId ? result.peaks : null;
}

/** Combines neighbouring peaks into as many bars as fit. */
function resample(peaks: number[], count: number): number[] {
  return Array.from({ length: count }, (_, i) => {
    const from = Math.floor((i * peaks.length) / count);
    const to = Math.max(from + 1, Math.floor(((i + 1) * peaks.length) / count));
    let sum = 0;
    for (let k = from; k < to; k++) sum += peaks[Math.min(k, peaks.length - 1)];
    return sum / (to - from) / 255;
  });
}

const BAR = 2;
const SPACE = 1.5;

export function SeekBar({ slim = false }: { slim?: boolean }) {
  const track = usePlayer((s) => s.track);
  const duration = usePlayer((s) => s.duration);
  const style = useSetting("seekbar");
  // Only files can be looked at.
  const waveform = style === "waveform" && !slim && !track?.service;
  const peaks = useWaveform(track?.id, waveform);
  const position = usePosition(waveform ? 120 : 250);

  const bar = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [dragging, setDragging] = useState<number | null>(null);
  const [hover, setHover] = useState<number | null>(null);

  useEffect(() => {
    const element = bar.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setWidth(element.clientWidth));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const enabled = track !== null && duration > 0;
  const shown = dragging ?? (enabled ? Math.min(1, position / duration) : 0);

  const fraction = (event: React.PointerEvent) => {
    const box = bar.current!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width));
  };

  const count = Math.floor(width / (BAR + SPACE));
  const bars = peaks && count > 0 ? resample(peaks, count) : null;

  return (
    <div className="seek" data-slim={slim || undefined}>
      <span className="seek-time">{time(shown * duration)}</span>
      <div
        ref={bar}
        className="seek-bar"
        data-waveform={bars ? "" : undefined}
        role="slider"
        tabIndex={enabled ? 0 : -1}
        aria-label="Position"
        aria-disabled={!enabled}
        aria-valuemin={0}
        aria-valuemax={Math.round(duration)}
        aria-valuenow={Math.round(shown * duration)}
        aria-valuetext={`${time(shown * duration)} of ${time(duration)}`}
        onPointerDown={(event) => {
          if (!enabled || event.button !== 0) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          setDragging(fraction(event));
        }}
        onPointerMove={(event) => {
          if (!enabled) return;
          setHover(fraction(event));
          if (dragging !== null) setDragging(fraction(event));
        }}
        onPointerUp={(event) => {
          if (dragging === null) return;
          player.seek(fraction(event) * duration);
          setDragging(null);
        }}
        onPointerCancel={() => setDragging(null)}
        onPointerLeave={() => setHover(null)}
        onKeyDown={(event) => {
          if (event.ctrlKey || event.altKey || event.shiftKey) return;
          const step = event.key === "ArrowRight" ? 5 : event.key === "ArrowLeft" ? -5 : 0;
          if (!step || !enabled) return;
          event.preventDefault();
          player.seek(Math.max(0, Math.min(duration - 1, position + step)));
        }}
      >
        {bars ? (
          <svg width={width} height="100%" preserveAspectRatio="none" aria-hidden>
            {bars.map((level, i) => {
              const x = (i + 0.5) / count;
              const height = Math.max(8, level * 100);
              const state =
                x <= shown ? "played" : hover !== null && x <= hover ? "ahead" : undefined;
              return (
                <rect
                  key={i}
                  x={i * (BAR + SPACE)}
                  y={`${50 - height / 2}%`}
                  width={BAR}
                  height={`${height}%`}
                  rx={1}
                  className={state}
                />
              );
            })}
          </svg>
        ) : (
          <div className="seek-line">
            <div className="seek-fill" style={{ transform: `scaleX(${shown})` }} />
            <div className="seek-knob" style={{ left: `${shown * 100}%` }} />
          </div>
        )}
        {enabled && hover !== null && (
          <span className="seek-hint" style={{ left: `${(dragging ?? hover) * 100}%` }}>
            {time((dragging ?? hover) * duration)}
          </span>
        )}
      </div>
      <span className="seek-time">{time(duration)}</span>
    </div>
  );
}
