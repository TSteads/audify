import { expect, test } from "vitest";

import { inHours, listeningStyle, peak } from "./recap";
import type { Recap } from "./types";

test("time in words", () => {
  expect(inHours(59)).toBe("0 minutes");
  expect(inHours(60)).toBe("1 minute");
  expect(inHours(3600)).toBe("1 hour");
  expect(inHours(7384)).toBe("2 hours and 3 minutes");
});

test("the peak of a year", () => {
  expect(peak([0, 0])).toBe(-1);
  expect(peak([1, 5, 5])).toBe(1);
});

test("listening style", () => {
  const hours = Array.from({ length: 24 }, () => 0);
  hours[23] = 500;
  hours[12] = 300;
  const style = listeningStyle({ hours, plays: 40, songs: 5 } as unknown as Recap);
  expect(style.name).toBe("Night Owl");
  expect(style.text).toContain("again and again");
});
