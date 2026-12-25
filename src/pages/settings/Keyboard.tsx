import { X } from "lucide-react";
import { useEffect, useState } from "react";

import { IconButton } from "../../components/controls";
import { ACTION_GROUPS, ACTIONS, comboFromEvent, comboLabel, usableGlobally } from "../../lib/shortcuts";
import type { Shortcut } from "../../lib/types";
import { updateSettings, useSetting } from "../../state/settings";
import { openDialog } from "../../state/ui";
import { api } from "../../lib/api";

type Scope = keyof Shortcut;

/** Keys the interface itself needs. */
const RESERVED = ["Tab", "Enter", "Escape", "Delete", "Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Alt+F4"];

export function Keyboard() {
  const shortcuts = useSetting("shortcuts");
  const [recording, setRecording] = useState<{ action: string; scope: Scope } | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const save = (action: string, scope: Scope, combo: string) => {
    const next = structuredClone(shortcuts);
    // A combination does one thing; taking it over frees it elsewhere.
    const previous = combo && Object.keys(next).find((id) => id !== action && next[id][scope] === combo);
    if (previous) {
      next[previous][scope] = "";
      const label = ACTIONS.find((a) => a.id === previous)?.label ?? previous;
      setMessage(`${comboLabel(combo)} was used for “${label}”, which now has no shortcut.`);
    } else setMessage(null);
    next[action][scope] = combo;
    updateSettings({ shortcuts: next });
  };

  useEffect(() => {
    if (!recording) return;
    const onKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape") return setRecording(null);
      const combo = comboFromEvent(event);
      if (!combo) return;
      if (RESERVED.includes(combo)) return setMessage(`${comboLabel(combo)} is already used by the app.`);
      if (recording.scope === "global" && !usableGlobally(combo)) {
        return setMessage("Shortcuts for other windows need Ctrl or Alt, so they don’t get in the way of typing.");
      }
      save(recording.action, recording.scope, combo);
      setRecording(null);
    };
    const cancel = () => setRecording(null);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("pointerdown", cancel);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("pointerdown", cancel);
      window.removeEventListener("blur", cancel);
    };
  });

  const cell = (action: string, scope: Scope) => {
    const combo = shortcuts[action]?.[scope] ?? "";
    const active = recording?.action === action && recording.scope === scope;
    const label = ACTIONS.find((a) => a.id === action)!.label;
    return (
      <span className="shortcut-cell">
        <button
          type="button"
          className="shortcut"
          data-recording={active || undefined}
          data-empty={!combo || undefined}
          aria-label={`${label}, ${scope === "app" ? "in Audify" : "in other windows"}: ${combo ? comboLabel(combo) : "not set"}`}
          onClick={() => {
            setMessage(null);
            setRecording({ action, scope });
          }}
        >
          {active ? "Press keys…" : combo ? comboLabel(combo) : "Set"}
        </button>
        {combo && !active && (
          <IconButton icon={X} size={14} label="Clear" onClick={() => save(action, scope, "")} />
        )}
      </span>
    );
  };

  return (
    <section className="setting-group">
      <p className="settings-summary">
        In Audify, the shortcuts are those of Spotify. While you type or play in another window, only
        the ones on the right work, so nothing happens by accident. Select a shortcut to change it.
        Media keys on your keyboard always work.
      </p>
      <p className="shortcut-message" role="status">
        {message}
      </p>
      {ACTION_GROUPS.map(({ title, actions }) => (
        <div key={title} className="setting-rows shortcuts">
          <div className="shortcut-row shortcut-heads">
            <h2>{title}</h2>
            <span>In Audify</span>
            <span>In other windows</span>
          </div>
          {actions.map(({ id, label }) => (
            <div key={id} className="shortcut-row">
              <span>{label}</span>
              {cell(id, "app")}
              {cell(id, "global")}
            </div>
          ))}
        </div>
      ))}
      <div className="button-row">
      <button
        type="button"
        className="button"
        onClick={() => {
          setMessage("All shortcuts are back to how they were at first.");
          // Audify fills in the usual ones for everything that is left out.
          updateSettings({ shortcuts: {} });
        }}
      >
        Usual shortcuts
      </button>
      <button
        type="button"
        className="button"
        onClick={() =>
          openDialog({
            type: "confirm",
            title: "Restore all settings?",
            text: "Every setting, including your shortcuts, goes back to how it was at first. Your music and playlists stay.",
            confirm: "Restore",
            run: () => api.resetSettings(),
          })
        }
      >
        Restore all settings to default
      </button>
      </div>
    </section>
  );
}
