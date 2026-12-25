import { type ReactNode } from "react";

import { navigate } from "../state/nav";
import { About } from "./settings/About";
import { Appearance } from "./settings/Appearance";
import { Interface } from "./settings/Interface";
import { Keyboard } from "./settings/Keyboard";
import { LibrarySettings } from "./settings/LibrarySettings";
import { Privacy } from "./settings/Privacy";
import { Profiles } from "./settings/Profiles";
import { Playback } from "./settings/Playback";
import { Wrapped } from "./settings/Wrapped";

const TABS: { id: string; label: string; content: () => ReactNode }[] = [
  { id: "appearance", label: "Appearance", content: Appearance },
  { id: "playback", label: "Playback", content: Playback },
  { id: "library", label: "Library", content: LibrarySettings },
  { id: "interface", label: "Interface", content: Interface },
  { id: "wrapped", label: "Wrapped", content: Wrapped },
  { id: "keyboard", label: "Keyboard", content: Keyboard },
  { id: "profiles", label: "Profiles", content: Profiles },
  { id: "privacy", label: "Privacy", content: Privacy },
  { id: "about", label: "About", content: About },
];

export function SettingsPage({ tab }: { tab: string }) {
  const current = TABS.find((t) => t.id === tab) ?? TABS[0];
  const Content = current.content;
  return (
    <div className="settings">
      <header className="page-head">
        <h1>Settings</h1>
        <div className="tabs" role="tablist">
          {TABS.map(({ id, label }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={id === current.id}
              onClick={() => navigate({ page: "settings", tab: id }, { replace: true })}
            >
              {label}
            </button>
          ))}
        </div>
      </header>
      <Content />
    </div>
  );
}
