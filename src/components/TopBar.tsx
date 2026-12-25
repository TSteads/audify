import { getCurrentWindow } from "@tauri-apps/api/window";
import { ChevronLeft, ChevronRight, Import, Menu, Search, Settings, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { goBack, goForward, navigate, useNav, useRoute } from "../state/nav";
import { updateSettings, useSetting } from "../state/settings";
import { useUi } from "../state/ui";
import { IconButton } from "./controls";

export function Logo({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" className="logo" aria-hidden>
      <path d="M3.2 20.4 12 4.2l8.8 16.2" className="logo-letter" />
      <path d="M9 19.2v2M12 14.6v6.6M15 17.4v3.8" className="logo-bars" />
    </svg>
  );
}

function SearchField() {
  const route = useRoute();
  const query = route.page === "search" ? route.query : "";
  const [text, setText] = useState(query);
  const input = useRef<HTMLInputElement>(null);
  const focus = useUi((s) => s.focusSearch);

  useEffect(() => setText(query), [query]);
  useEffect(() => {
    if (focus) {
      input.current?.focus();
      input.current?.select();
    }
  }, [focus]);

  const change = (value: string) => {
    setText(value);
    // One history entry per search, not one per letter.
    if (route.page === "search") navigate({ page: "search", query: value }, { replace: true });
    else if (value.trim()) navigate({ page: "search", query: value });
  };

  return (
    <div className="search-field">
      <Search size={16} aria-hidden />
      <input
        ref={input}
        value={text}
        placeholder="Search your library"
        aria-label="Search your library"
        spellCheck={false}
        onChange={(event) => change(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            if (text) change("");
            else event.currentTarget.blur();
          }
        }}
      />
      {text && (
        <IconButton
          icon={X}
          size={15}
          label="Clear search"
          onClick={() => {
            change("");
            input.current?.focus();
          }}
        />
      )}
    </div>
  );
}

/** Window buttons in the style of Windows 11. */
export function WindowControls() {
  const window = getCurrentWindow();
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const update = () => void window.isMaximized().then(setMaximized, () => {});
    update();
    const stop = window.onResized(update);
    return () => void stop.then((off) => off());
  }, [window]);
  return (
    <div className="window-controls">
      <button type="button" aria-label="Minimise" onClick={() => void window.minimize()}>
        <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0 5h10" /></svg>
      </button>
      <button
        type="button"
        aria-label={maximized ? "Restore" : "Maximise"}
        onClick={() => void window.toggleMaximize()}
      >
        <svg viewBox="0 0 10 10" width="10" height="10">
          {maximized ? <path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" /> : <path d="M.5.5h9v9h-9z" />}
        </svg>
      </button>
      <button type="button" className="close" aria-label="Close" onClick={() => void window.close()}>
        <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0 0l10 10M10 0L0 10" /></svg>
      </button>
    </div>
  );
}

export function TopBar() {
  const canGoBack = useNav((s) => s.index > 0);
  const canGoForward = useNav((s) => s.index < s.entries.length - 1);
  const sidebarOpen = useSetting("sidebarOpen");
  const onSettings = useRoute().page === "settings";
  return (
    <header className="topbar" data-tauri-drag-region>
      <div className="topbar-start" data-tauri-drag-region>
        <IconButton
          icon={Menu}
          size={20}
          label={sidebarOpen ? "Hide the tabs" : "Show the tabs"}
          aria-expanded={sidebarOpen}
          onClick={() => updateSettings({ sidebarOpen: !sidebarOpen })}
        />
        <div className="brand" data-tauri-drag-region>
          <Logo />
          <span>Audify</span>
        </div>
        <IconButton icon={ChevronLeft} size={20} label="Back" disabled={!canGoBack} onClick={goBack} />
        <IconButton
          icon={ChevronRight}
          size={20}
          label="Forward"
          disabled={!canGoForward}
          onClick={goForward}
        />
      </div>
      <SearchField />
      <div className="topbar-end" data-tauri-drag-region>
        <button
          type="button"
          className="button primary small"
          onClick={() => navigate({ page: "import" })}
        >
          <Import size={16} /> Import music
        </button>
        <IconButton
          icon={Settings}
          label="Settings"
          active={onSettings}
          onClick={() => navigate({ page: "settings", tab: "appearance" })}
        />
        <WindowControls />
      </div>
    </header>
  );
}
