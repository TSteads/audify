import { describe, expect, it } from "vitest";

import { inOrder, moveNextTo } from "./order";

const items = ["home", "search", "albums", "liked"].map((id) => ({ id }));
const ids = (saved: string[]) => inOrder(items, saved).map((item) => item.id);

describe("the order of the tabs", () => {
  it("follows the saved order and survives unknown and missing ids", () => {
    expect(ids([])).toEqual(["home", "search", "albums", "liked"]);
    expect(ids(["liked", "home", "search", "albums"])).toEqual(["liked", "home", "search", "albums"]);
    expect(ids(["liked", "gone", "search", "liked", "home"])).toEqual(["liked", "search", "albums", "home"]);
    expect(ids(["liked", "albums"])).toEqual(["home", "search", "liked", "albums"]);
  });

  it("moves a tab before or after another", () => {
    const all = ["a", "b", "c", "d"];
    expect(moveNextTo(all, "a", "c", "after")).toEqual(["b", "c", "a", "d"]);
    expect(moveNextTo(all, "d", "a", "before")).toEqual(["d", "a", "b", "c"]);
    expect(moveNextTo(all, "b", "b", "after")).toEqual(all);
  });
});
