/** Building blocks for the settings pages. */
import { type ReactNode, useEffect, useState } from "react";

import { Switch } from "../../components/controls";
import type { Settings } from "../../lib/types";
import { updateSettings, useSetting } from "../../state/settings";

export function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="setting-group">
      <h2>{title}</h2>
      <div className="setting-rows">{children}</div>
    </section>
  );
}

export function Row({
  title,
  text,
  children,
}: {
  title: string;
  text?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="setting-row">
      <div>
        <span className="setting-title">{title}</span>
        {text && <span className="setting-text">{text}</span>}
      </div>
      {children && <div className="setting-control">{children}</div>}
    </div>
  );
}

type KeysOf<T> = { [K in keyof Settings]: Settings[K] extends T ? K : never }[keyof Settings];

export function SwitchRow({
  setting,
  title,
  text,
}: {
  setting: KeysOf<boolean>;
  title: string;
  text?: ReactNode;
}) {
  const checked = useSetting(setting);
  return (
    <Row title={title} text={text}>
      <Switch checked={checked} label={title} onChange={(on) => updateSettings({ [setting]: on })} />
    </Row>
  );
}

export function ChoiceRow<K extends KeysOf<string>>({
  setting,
  title,
  text,
  options,
}: {
  setting: K;
  title: string;
  text?: ReactNode;
  options: { value: Settings[K]; label: string }[];
}) {
  const value = useSetting(setting);
  return (
    <Row title={title} text={text}>
      <select
        className="select"
        aria-label={title}
        value={value}
        onChange={(event) => updateSettings({ [setting]: event.target.value })}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </Row>
  );
}

/** Follows the pointer at once, and saves when it is let go. */
export function SliderRow({
  setting,
  title,
  text,
  min,
  max,
  step,
  format,
}: {
  setting: KeysOf<number>;
  title: string;
  text?: ReactNode;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
}) {
  const saved = useSetting(setting);
  const [value, setValue] = useState(saved);
  useEffect(() => setValue(saved), [saved]);
  const save = () => value !== saved && updateSettings({ [setting]: value });
  return (
    <Row title={title} text={text}>
      <output className="slider-value">{format(value)}</output>
      <input
        type="range"
        className="slider"
        aria-label={title}
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ "--fill": `${((value - min) / (max - min)) * 100}%` } as React.CSSProperties}
        onChange={(event) => setValue(Number(event.target.value))}
        onPointerUp={save}
        onKeyUp={save}
        onBlur={save}
      />
    </Row>
  );
}

/** Switches for the items of a list of hidden things. */
export function VisibilityRows({
  setting,
  items,
}: {
  setting: "hiddenSidebar" | "hiddenHome";
  items: { id: string; label: string }[];
}) {
  const hidden = useSetting(setting);
  return (
    <div className="check-grid">
      {items.map(({ id, label }) => (
        <label key={id} className="check">
          <input
            type="checkbox"
            checked={!hidden.includes(id)}
            onChange={(event) =>
              updateSettings({
                [setting]: event.target.checked ? hidden.filter((h) => h !== id) : [...hidden, id],
              })
            }
          />
          {label}
        </label>
      ))}
    </div>
  );
}
