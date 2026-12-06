// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import { beforeEach, expect, it, vi } from "vitest";
import type { ConnectedDevice } from "./backend";
import { yc500Default } from "../pages/Switches";
import { clearSwitchHistory, loadSwitchHistory, saveSwitchHistory, switchHistoryKey } from "./switch-history";
vi.mock("@/lib/i18n", () => ({ t: (s: string) => s }));
const store = new Map<string, string>();
Object.defineProperty(globalThis, "localStorage", { configurable: true, value: {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
  key: (i: number) => [...store.keys()][i] ?? null,
  get length() { return store.size; },
} });
const board = { spec: { id: 1466 }, path: "keyboard-a", revision: 0x107 } as ConnectedDevice;
beforeEach(() => store.clear());
it("retains sent settings across reloads without inventing other keys", () => {
  const key = switchHistoryKey(board, 0);
  saveSwitchHistory(key, [{ ...yc500Default(4), travel: 0.5 }]);
  saveSwitchHistory(key, [{ ...yc500Default(7), rapidTrigger: true }]);
  expect(loadSwitchHistory(key).map((k) => [k.slot, k.travel])).toEqual([[4, 0.5], [7, 1.9]]);
  expect(loadSwitchHistory(switchHistoryKey(board, 1))).toEqual([]);
  expect(loadSwitchHistory(switchHistoryKey({ ...board, revision: 0x108 }, 0))).toEqual([]);
  expect(loadSwitchHistory(switchHistoryKey({ ...board, path: "keyboard-b" }, 0))).toEqual([]);
});
it("clears all profiles and firmware versions after a reset", () => {
  for (const p of [0, 1]) saveSwitchHistory(switchHistoryKey(board, p), [yc500Default(0)]);
  store.set("unrelated", "keep");
  clearSwitchHistory(1466);
  expect([...store.entries()]).toEqual([["unrelated", "keep"]]);
});
it("ignores malformed local records", () => {
  for (const value of ["{", "null", '[{"slot":0}]', '[null]']) {
    store.set("bad", value);
    expect(loadSwitchHistory("bad")).toEqual([]);
  }
});
