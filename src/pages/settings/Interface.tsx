import { isUsualLayout, USUAL_LAYOUT } from "../../components/Panels";
import { NAV_ITEMS } from "../../components/Sidebar";
import { onSide, sideOf, type SidePanel } from "../../lib/layout";
import { updateSettings, useSetting, useSettingsStore } from "../../state/settings";
import { HOME_SECTIONS } from "../Home";
import { Discord } from "./Discord";
import { ChoiceRow, Group, Row, SwitchRow, VisibilityRows } from "./parts";

// Home always stays, so there is a way back from anywhere.
const SIDEBAR_ITEMS = [
  ...NAV_ITEMS.filter((item) => item.id !== "home"),
  { id: "tree", label: "Playlists and folders list" },
];

/** The same as dragging the panels, without a mouse. */
function Layout() {
  const order = useSetting("panelOrder");
  // Any of the sizes can have changed as well.
  useSettingsStore((s) => s.settings);
  const side = (panel: SidePanel, title: string) => (
    <Row title={title}>
      <select
        className="select"
        aria-label={title}
        value={sideOf(order, panel)}
        onChange={(event) =>
          updateSettings({
            panelOrder: onSide(order, panel, event.target.value as "left" | "right"),
          })
        }
      >
        <option value="left">Left</option>
        <option value="right">Right</option>
      </select>
    </Row>
  );
  return (
    <Group title="Layout">
      {side("sidebar", "Tabs and playlists")}
      {side("queue", "Queue")}
      <ChoiceRow
        setting="playerPlace"
        title="Online player"
        text="The player of Spotify, SoundCloud and YouTube."
        options={[
          { value: "sidebar", label: "Below the tabs" },
          { value: "queue", label: "Below the queue" },
          { value: "content", label: "In the corner of the page" },
        ]}
      />
      <Row
        title="Sizes and places"
        text="Drag the edges between the panels to resize them, and their grips to move them."
      >
        <button
          type="button"
          className="button small"
          disabled={isUsualLayout()}
          onClick={() => updateSettings(USUAL_LAYOUT)}
        >
          Usual layout
        </button>
      </Row>
    </Group>
  );
}

export function Interface() {
  const autostart = useSetting("autostart");
  const order = useSetting("sidebarOrder");
  return (
    <>
      <Group title="Look and feel">
        <SwitchRow setting="animations" title="Animations" />
        <SwitchRow
          setting="compactPlayer"
          title="Compact player"
          text="A slimmer player at the bottom, with a plain progress bar."
        />
      </Group>
      <Layout />
      <Group title="Show in the sidebar">
        <VisibilityRows setting="hiddenSidebar" items={SIDEBAR_ITEMS} />
        <Row title="Order of the tabs" text="Drag the tabs up and down in the sidebar itself.">
          <button
            type="button"
            className="button small"
            disabled={order.length === 0}
            onClick={() => updateSettings({ sidebarOrder: [] })}
          >
            Usual order
          </button>
        </Row>
      </Group>
      <Group title="Show on Home">
        <VisibilityRows setting="hiddenHome" items={HOME_SECTIONS} />
      </Group>
      <Group title="Starting and closing">
        <ChoiceRow
          setting="startPage"
          title="Open with"
          options={[
            { value: "home", label: "Home" },
            { value: "library", label: "Your Library" },
            { value: "last", label: "The page I was on" },
          ]}
        />
        <SwitchRow setting="autostart" title="Start with Windows" />
        {autostart && (
          <SwitchRow
            setting="startMinimized"
            title="Start in the background"
            text="Does not open its window when Windows starts Audify."
          />
        )}
        <SwitchRow
          setting="closeToTray"
          title="Keep running when closed"
          text="Closing the window hides it, and music keeps playing. Quit from the tray icon."
        />
        <SwitchRow
          setting="minimizeToTray"
          title="Minimise to the tray"
          text="Hides the taskbar button while minimised."
        />
      </Group>
      <Group title="Notifications">
        <SwitchRow
          setting="notifications"
          title="Announce new songs"
          text="Shows a Windows notification when the song changes and Audify is not in front."
        />
      </Group>
      <Discord />
    </>
  );
}
