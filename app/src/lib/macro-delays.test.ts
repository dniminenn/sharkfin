// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { MacroEvent } from "./backend";
import { sharedDelay, withDelay } from "./macro-delays";

const events: MacroEvent[] = [
  { kind: "key", usage: 0xe0, pressed: true, delayMs: 84 },
  { kind: "mouseButton", button: 0, pressed: true, delayMs: 10 },
  { kind: "mouseMove", dx: 4, dy: 0, delayMs: 8 },
];

describe("macro delays", () => {
  it("sets every delay and keeps the events", () => {
    expect(withDelay(events, 1)).toEqual([
      { kind: "key", usage: 0xe0, pressed: true, delayMs: 1 },
      { kind: "mouseButton", button: 0, pressed: true, delayMs: 1 },
      { kind: "mouseMove", dx: 4, dy: 0, delayMs: 1 },
    ]);
    expect(withDelay(events, 0).map((e) => e.delayMs)).toEqual([0, 0, 0]);
  });

  it("keeps a mouse move inside its one byte", () => {
    expect(withDelay(events, 70000).map((e) => e.delayMs)).toEqual([65535, 65535, 255]);
    expect(withDelay(events, -5).map((e) => e.delayMs)).toEqual([0, 0, 0]);
    expect(withDelay(events, Number.NaN).map((e) => e.delayMs)).toEqual([0, 0, 0]);
  });

  it("reports a delay only when every event has it", () => {
    expect(sharedDelay(events)).toBeNull();
    expect(sharedDelay(withDelay(events, 3))).toBe(3);
    expect(sharedDelay([])).toBeNull();
  });
});
