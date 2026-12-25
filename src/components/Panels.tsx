/** Lets the user give the panels another size, side or place. */
import { ArrowLeftToLine, ArrowRightToLine, GripHorizontal, PanelBottom, RotateCcw } from "lucide-react";
import { type KeyboardEvent, type PointerEvent, useRef } from "react";

import { movedTo, onSide, sideOf, type SidePanel } from "../lib/layout";
import type { Panel } from "../lib/types";
import { startDrag, useDrag, useDropTarget } from "../state/drag";
import { getSettings, updateSettings, useSetting } from "../state/settings";
import { type MenuItem, openMenu, useUi } from "../state/ui";

const NAMES = { sidebar: "tabs", queue: "queue", player: "online player" };

/** What the pages need to stay usable, together with the gaps. */
const ROOM = 372;
const LIMITS = { sidebar: [208, 480], queue: [240, 600], player: [204, 900] } as const;
const SETTING = { sidebar: "sidebarWidth", queue: "queueWidth", player: "playerHeight" } as const;

/** The panels on screen from left to right, and the one that has the players of
 *  the services below it. Without one, these stay in a corner of the page. */
export function useLayout(): { columns: Panel[]; playerBelow: Panel | null } {
  const order = useSetting("panelOrder");
  const place = useSetting("playerPlace");
  const sidebar = useSetting("sidebarOpen");
  const queue = useUi((s) => s.queueOpen);
  const columns = order.filter(
    (panel) => panel === "content" || (panel === "sidebar" ? sidebar : queue),
  );
  return { columns, playerBelow: place !== "content" && columns.includes(place) ? place : null };
}

export const USUAL_LAYOUT = {
  panelOrder: ["sidebar", "content", "queue"] as Panel[],
  playerPlace: "sidebar" as Panel,
  sidebarWidth: 0,
  queueWidth: 0,
  playerHeight: 0,
};

export function isUsualLayout(): boolean {
  const settings = getSettings();
  return Object.entries(USUAL_LAYOUT).every(
    ([key, value]) => String(settings[key as keyof typeof USUAL_LAYOUT]) === String(value),
  );
}

function panelMenu(panel: SidePanel | "player"): MenuItem[] {
  const settings = getSettings();
  const { panelOrder, playerPlace } = settings;
  const moves: MenuItem[] =
    panel === "player"
      ? ([
          ["sidebar", "Put below the tabs"],
          ["queue", "Put below the queue"],
          ["content", "Put in the corner of the page"],
        ] as const).map(([place, label]) => ({
          label,
          icon: <PanelBottom size={16} />,
          disabled: playerPlace === place,
          run: () => updateSettings({ playerPlace: place }),
        }))
      : (["left", "right"] as const).map((side) => ({
          label: `Move to the ${side}`,
          icon: side === "left" ? <ArrowLeftToLine size={16} /> : <ArrowRightToLine size={16} />,
          disabled: sideOf(panelOrder, panel) === side,
          run: () => updateSettings({ panelOrder: onSide(panelOrder, panel, side) }),
        }));
  return [
    ...moves,
    { type: "separator" },
    {
      label: "Usual size",
      icon: <RotateCcw size={16} />,
      disabled: settings[SETTING[panel]] === 0,
      run: () => updateSettings({ [SETTING[panel]]: 0 }),
    },
    {
      label: "Usual layout for everything",
      icon: <RotateCcw size={16} />,
      disabled: isUsualLayout(),
      run: () => updateSettings(USUAL_LAYOUT),
    },
  ];
}

/** Spread onto the part of a panel it can be dragged by. */
export function panelHandle(panel: SidePanel | "player") {
  return {
    title: `Drag to move the ${NAMES[panel]}`,
    onPointerDown: (event: PointerEvent) =>
      startDrag(event, () => ({ type: "panel", id: panel, label: `Move the ${NAMES[panel]}` })),
    onContextMenu: (event: React.MouseEvent) => {
      event.preventDefault();
      openMenu(event, panelMenu(panel));
    },
  };
}

export function PanelGrip({ panel }: { panel: SidePanel }) {
  return (
    <div className="panel-grip" {...panelHandle(panel)}>
      <GripHorizontal size={16} aria-hidden />
    </div>
  );
}

/** Spread onto a panel, so others can be dropped next to it. */
export function usePanelDrop(target: Panel): { "data-drop": string } {
  const { columns } = useLayout();
  const drop = useDropTarget(`panel:${target}`, {
    accepts: (payload) => {
      if (payload.type !== "panel") return [];
      const { panelOrder, playerPlace } = getSettings();
      if (payload.id === "player") return playerPlace === target ? [] : ["inside"];
      const panel = payload.id;
      return (["before", "after"] as const).filter((place) =>
        movedTo(panelOrder, columns, panel, target, place),
      );
    },
    drop: (payload, place) => {
      if (payload.type !== "panel") return;
      if (payload.id === "player") return updateSettings({ playerPlace: target });
      if (place === "inside") return;
      const next = movedTo(getSettings().panelOrder, columns, payload.id, target, place);
      if (next) updateSettings({ panelOrder: next });
    },
  });
  // The mark is drawn between the panels, by `PanelDropMark`.
  return { "data-drop": drop["data-drop"] };
}

/** Shows where a dragged panel will go. */
export function PanelDropMark() {
  const { columns } = useLayout();
  const over = useDrag((s) => (s.payload?.type === "panel" ? s.over : null));
  if (!over) return null;
  const column = columns.indexOf(over.id.replace("panel:", "") as Panel) + 1;
  return <div className="panel-drop" data-place={over.place} style={{ gridColumn: column }} />;
}

/** Sets a size at once, and saves it when the pointer lets go. */
function useResize(panel: SidePanel | "player", grows: 1 | -1) {
  const saved = useSetting(SETTING[panel]);
  const start = useRef<{ at: number; size: number; latest: number } | null>(null);
  const vertical = panel === "player";

  const measure = (handle: Element) => {
    const element = handle
      .closest(".shell")!
      .querySelector(vertical ? ".online-player iframe" : `.${panel}`)!;
    return vertical ? element.clientHeight : element.getBoundingClientRect().width;
  };
  const limit = (handle: Element, size: number) => {
    const [min, max] = LIMITS[panel];
    const other = handle.closest(".shell")!.querySelector(panel === "sidebar" ? ".queue" : ".sidebar");
    const taken = panel === "sidebar" ? LIMITS.queue[0] : (other?.clientWidth ?? 0);
    const room = vertical ? window.innerHeight * 0.55 : window.innerWidth - ROOM - (other ? taken : 0);
    return Math.round(Math.max(min, Math.min(size, max, room)));
  };
  /** Straight to the page, as rendering everything for each step would lag. */
  const show = (handle: Element, size: number) => {
    const shell = handle.closest<HTMLElement>(".shell")!;
    if (size) shell.style.setProperty(`--${panel}-wanted`, `${size}px`);
    else shell.style.removeProperty(`--${panel}-wanted`);
  };
  const stop = () => {
    start.current = null;
    delete document.documentElement.dataset.resizing;
  };

  return {
    role: "separator",
    tabIndex: 0,
    "aria-label": `Size of the ${NAMES[panel]}`,
    "aria-orientation": vertical ? ("horizontal" as const) : ("vertical" as const),
    "aria-valuemin": LIMITS[panel][0],
    "aria-valuemax": LIMITS[panel][1],
    "aria-valuenow": saved || { sidebar: 244, queue: 312, player: 204 }[panel],
    title: "Drag to resize, double-click for the usual size",
    onPointerDown: (event: PointerEvent) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      const size = measure(event.currentTarget);
      start.current = { at: vertical ? event.clientY : event.clientX, size, latest: size };
      document.documentElement.dataset.resizing = vertical ? "rows" : "columns";
    },
    onPointerMove: (event: PointerEvent) => {
      const from = start.current;
      if (!from) return;
      const moved = (vertical ? event.clientY : event.clientX) - from.at;
      from.latest = limit(event.currentTarget, from.size + moved * grows);
      show(event.currentTarget, from.latest);
    },
    onPointerUp: () => {
      const from = start.current;
      stop();
      if (from && from.latest !== from.size) updateSettings({ [SETTING[panel]]: from.latest });
    },
    onPointerCancel: (event: PointerEvent) => {
      if (start.current) show(event.currentTarget, saved);
      stop();
    },
    onDoubleClick: () => updateSettings({ [SETTING[panel]]: 0 }),
    onKeyDown: (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.shiftKey) return;
      const keys = vertical ? ["ArrowUp", "ArrowDown"] : ["ArrowLeft", "ArrowRight"];
      const direction = event.key === keys[0] ? -1 : event.key === keys[1] ? 1 : 0;
      if (event.key !== "Enter" && !direction) return;
      event.preventDefault();
      const size = measure(event.currentTarget) + direction * grows * 16;
      updateSettings({ [SETTING[panel]]: direction ? limit(event.currentTarget, size) : 0 });
    },
    onContextMenu: (event: React.MouseEvent) => {
      event.preventDefault();
      openMenu(event, panelMenu(panel));
    },
  };
}

/** The edge between a panel at the side and the page. */
export function PanelEdge({ panel, columns }: { panel: SidePanel; columns: Panel[] }) {
  const column = columns.indexOf(panel);
  const left = column < columns.indexOf("content");
  const handle = useResize(panel, left ? 1 : -1);
  return (
    <div
      className="panel-edge"
      data-side={left ? "left" : "right"}
      style={{ gridColumn: column + 1 }}
      {...handle}
    />
  );
}

/** The upper edge of the players of the services. */
export function PlayerEdge() {
  return <div className="player-edge" {...useResize("player", -1)} />;
}
