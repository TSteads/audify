import { expect, test } from "vitest";

import { gridOf, movedTo, onSide, sideOf } from "./layout";
import type { Panel } from "./types";

const usual: Panel[] = ["sidebar", "content", "queue"];

test("sides", () => {
  expect(sideOf(usual, "sidebar")).toBe("left");
  expect(onSide(usual, "sidebar", "right")).toEqual(["content", "queue", "sidebar"]);
  expect(onSide(usual, "queue", "left")).toEqual(["queue", "sidebar", "content"]);
  expect(sideOf(onSide(usual, "queue", "left"), "queue")).toBe("left");
});

test("dropping a panel next to another", () => {
  expect(movedTo(usual, usual, "sidebar", "content", "after")).toEqual(["content", "sidebar", "queue"]);
  // It is there already.
  expect(movedTo(usual, usual, "sidebar", "content", "before")).toBeNull();
  // The queue is hidden, so nobody would see a difference.
  expect(movedTo(["content", "sidebar", "queue"], ["sidebar", "content"], "sidebar", "content", "after")).toBeNull();
});

test("the grid of the window", () => {
  expect(gridOf(usual, "sidebar")).toEqual({
    gridTemplateColumns: "var(--sidebar-width) minmax(0, 1fr) var(--queue-width)",
    gridTemplateAreas:
      '"topbar topbar topbar" "sidebar content queue" "online content queue" "player player player"',
  });
  expect(gridOf(["content"], null).gridTemplateAreas).toBe('"topbar" "content" "content" "player"');
});
