import { expect, test } from "vitest";

import { contrast, parseHex, SCHEMES, toHex, toHsv } from "./colour";

test("colours survive the way to the wheel and back", () => {
  for (const hex of ["#000000", "#ffffff", "#5cc3ee", "#c9793a", "#010203", "#ff0000", "#7f00ff"]) {
    expect(toHex(toHsv(hex))).toBe(hex);
  }
  expect(toHsv("#00ff00")).toEqual({ h: 120, s: 1, v: 1 });
});

test("hex codes can be written in several ways", () => {
  expect(parseHex("ABC")).toBe("#aabbcc");
  expect(parseHex(" #5CC3EE ")).toBe("#5cc3ee");
  expect(parseHex("#12345")).toBeNull();
  expect(parseHex("red")).toBeNull();
});

test("text is readable in every built-in scheme", () => {
  for (const { name, colours } of [...SCHEMES.dark, ...SCHEMES.light]) {
    for (const surface of [colours.background, colours.sidebar, colours.panel, colours.player]) {
      expect(contrast(colours.text, surface), name).toBeGreaterThan(7);
      expect(contrast(colours.muted, surface), name).toBeGreaterThan(4.5);
    }
  }
});
