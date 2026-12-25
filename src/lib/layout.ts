/** Where the panels of the window are. */
import { moveNextTo } from "./order";
import type { Panel } from "./types";

export type Side = "left" | "right";
export type SidePanel = Exclude<Panel, "content">;

export function sideOf(order: Panel[], panel: SidePanel): Side {
  return order.indexOf(panel) < order.indexOf("content") ? "left" : "right";
}

/** The order with a panel at the outer edge of a side. */
export function onSide(order: Panel[], panel: SidePanel, side: Side): Panel[] {
  const rest = order.filter((other) => other !== panel);
  return side === "left" ? [panel, ...rest] : [...rest, panel];
}

/** The order with a panel dropped next to another, or nothing if that changes
 *  nothing the user can see. */
export function movedTo(
  order: Panel[],
  shown: Panel[],
  panel: SidePanel,
  target: Panel,
  place: "before" | "after",
): Panel[] | null {
  const next = moveNextTo(order, panel, target, place) as Panel[];
  const visible = (list: Panel[]) => list.filter((p) => shown.includes(p)).join();
  return visible(next) === visible(order) ? null : next;
}

/** The columns and rows of the window's grid. */
export function gridOf(columns: Panel[], player: Panel | null): React.CSSProperties {
  const row = (names: string[]) => `"${names.join(" ")}"`;
  return {
    gridTemplateColumns: columns
      .map((panel) => (panel === "content" ? "minmax(0, 1fr)" : `var(--${panel}-width)`))
      .join(" "),
    gridTemplateAreas: [
      row(columns.map(() => "topbar")),
      row(columns),
      row(columns.map((panel) => (panel === player ? "online" : panel))),
      row(columns.map(() => "player")),
    ].join(" "),
  };
}
