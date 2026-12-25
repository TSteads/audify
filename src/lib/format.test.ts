import { expect, test } from "vitest";

import { compareVersions, fileName, length, relativeDate, time } from "./format";
import { comboFromEvent, comboLabel } from "./shortcuts";
import { routeOfKey } from "../state/nav";

test("times and lengths", () => {
  expect(time(65.9)).toBe("1:05");
  expect(time(3725)).toBe("1:02:05");
  expect(time(NaN)).toBe("0:00");
  expect(length(5400)).toBe("1 hr 30 min");
  expect(length(7200)).toBe("2 hr");
  expect(length(20)).toBe("20 sec");
});

test("relative dates", () => {
  const now = 1_700_000_000_000;
  expect(relativeDate(now - 30_000, now)).toBe("Just now");
  expect(relativeDate(now - 60_000, now)).toBe("1 minute ago");
  expect(relativeDate(now - 3 * 86_400_000, now)).toBe("3 days ago");
});

test("versions compare by number", () => {
  expect(compareVersions("v1.10.0", "1.9.2")).toBeGreaterThan(0);
  expect(compareVersions("0.1.0", "0.1.0")).toBe(0);
});

test("file names", () => {
  expect(fileName("C:\\Music\\a b.mp3")).toBe("a b.mp3");
});

test("shortcut names", () => {
  const event = { ctrlKey: true, altKey: false, shiftKey: true, metaKey: false, code: "KeyM" };
  expect(comboFromEvent(event)).toBe("Ctrl+Shift+M");
  expect(comboFromEvent({ ...event, code: "ShiftLeft" })).toBeNull();
  expect(comboLabel("Ctrl+ArrowRight")).toBe("Ctrl + →");
  expect(comboFromEvent({ ...event, ctrlKey: false, altKey: true, code: "Digit0" })).toBe("Alt+Shift+0");
});

test("the place a song is playing from", () => {
  expect(routeOfKey("playlist:12")).toEqual({ page: "playlist", id: 12 });
  expect(routeOfKey("library:songs@spotify")).toEqual({ page: "library", tab: "songs" });
  expect(routeOfKey("genre:Drum: Bass")).toEqual({ page: "genre", name: "Drum: Bass" });
  expect(routeOfKey("search")).toBeNull();
});
