// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import reports from "./layouts/hardware-reports.json";
import devices from "../../src-tauri/data/devices.json";
import type { BoardLayout } from "./layout-loader";

describe("reported hardware keymaps", () => {
  for (const report of reports) {
    it(`keeps issue #${report.issue}'s drawn keys on their reported slots`, () => {
      const layout = JSON.parse(readFileSync(new URL(
        `./layouts/vendor/${report.layout}.json`, import.meta.url,
      ), "utf8")) as BoardLayout & { local: boolean };
      const bytes = report.keymap.split(" ").map((b) => parseInt(b, 16));
      expect(bytes).toHaveLength(512);
      expect(layout.local).toBe(true);
      expect(devices.find((d) => d.id === report.id)?.keyLayout).toBe(report.layout);
      const assigned = layout.keys.filter((k) => k.matrixIndex !== null);
      expect(assigned.length).toBeGreaterThan(60);
      expect(new Set(assigned.map((k) => k.matrixIndex)).size).toBe(assigned.length);
      for (const key of assigned) {
        const slot = key.matrixIndex!;
        expect(bytes.slice(slot * 4, slot * 4 + 4), key.code).toEqual(key.matrixEntry);
      }
      if (report.id === 773) {
        const key = (code: string) => layout.keys.find((k) => k.code === code)!;
        expect(layout.keys).toHaveLength(109);
        expect(key("IntlBackslash").matrixEntry).toEqual([0, 0, 100, 0]);
        expect(key("IntlHash").matrixEntry).toEqual([0, 0, 50, 0]);
        expect(key("Enter").h).toBeGreaterThan(key("Enter").w);
        expect(key("ShiftLeft").w).toBeLessThan(60);
        expect(layout.keys.some((k) => k.hidUsage === 49)).toBe(false);
        for (const code of ["LaunchCalculator", "AudioVolumeMute", "AudioVolumeDown", "AudioVolumeUp"]) {
          expect(key(code).y).toBe(1);
          expect(key(code).matrixIndex).not.toBeNull();
        }
        expect(devices.filter((d) => d.keyLayout === report.layout).map((d) => d.id)).toEqual([773]);
      }
      if (report.id === 3813) {
        expect(layout.keys.find((k) => k.code === "F13")?.matrixIndex).toBeNull();
        // Other revisions keep their own geometry and mapping.
        expect(devices.filter((d) => d.keyLayout === report.layout).map((d) => d.id)).toEqual([3813]);
      }
    });
  }
});
