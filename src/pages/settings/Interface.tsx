import { NAV_ITEMS } from "../../components/Sidebar";
import { useSetting } from "../../state/settings";
import { HOME_SECTIONS } from "../Home";
import { ChoiceRow, Group, SwitchRow, VisibilityRows } from "./parts";

// Home always stays, so there is a way back from anywhere.
const SIDEBAR_ITEMS = [
  ...NAV_ITEMS.filter((item) => item.id !== "home"),
  { id: "tree", label: "Playlists and folders list" },
];

export function Interface() {
  const autostart = useSetting("autostart");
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
      <Group title="Show in the sidebar">
        <VisibilityRows setting="hiddenSidebar" items={SIDEBAR_ITEMS} />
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
    </>
  );
}
