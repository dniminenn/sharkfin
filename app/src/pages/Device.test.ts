// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import { beforeEach, describe, expect, it, vi } from "vitest";
import { isValidElement, type ReactNode } from "react";
import DevicePage from "./Device";
import type { ConnectedDevice } from "@/lib/backend";
import devices from "../../src-tauri/data/devices.json";

const state = vi.hoisted(() => ({ calls: 0 }));
vi.mock("react", async (original) => ({
  ...await original<typeof import("react")>(),
  useState: (initial: unknown) => [state.calls++ === 0
    ? { revision: "1.05", sleep: {}, options: null, autoOs: false }
    : initial, vi.fn()],
  useEffect: vi.fn(),
  useCallback: (fn: unknown) => fn,
}));
vi.mock("@/lib/backend", () => ({}));
vi.mock("@/lib/i18n", () => ({ t: (s: string) => s }));

function contains(node: ReactNode, test: (props: Record<string, unknown>) => boolean): boolean {
  if (Array.isArray(node)) return node.some((child) => contains(child, test));
  if (!isValidElement<Record<string, unknown>>(node)) return false;
  return test(node.props) || contains(node.props.children as ReactNode, test);
}

beforeEach(() => { state.calls = 0; });
describe("display without recorded dimensions", () => {
  it.each([1386])("shows board %i's display without offering image uploads", (id) => {
    const spec = devices.find((d) => d.id === id)!;
    const page = DevicePage({ device: {
      spec, path: "test", deviceId: id, link: "cable",
    } as unknown as ConnectedDevice });
    expect(contains(page, (p) => p.title === "Display")).toBe(true);
    expect(contains(page, (p) => p.type === "file")).toBe(false);
    expect(contains(page, (p) => p.children ===
      "sharkfin reads this display but cannot draw on it: its size is not recorded.")).toBe(true);
  });
  it.each(["unknown", "yc500"])("keeps K8 image uploads blocked with family %s", (family) => {
    const spec = { ...devices.find((d) => d.id === 1055)!, family };
    const page = DevicePage({ device: {
      spec, path: "test", deviceId: 1055, link: "cable",
    } as unknown as ConnectedDevice });
    expect(contains(page, (p) => p.title === "Display")).toBe(true);
    expect(contains(page, (p) => p.type === "file")).toBe(false);
    expect(contains(page, (p) => p.children ===
      "sharkfin reads this display but cannot draw on it yet.")).toBe(true);
  });
  it("does not invent a display on the Akko", () => {
    const page = DevicePage({ device: {
      spec: devices.find((d) => d.id === 773)!, path: "test", deviceId: 773, link: "cable",
    } as unknown as ConnectedDevice });
    expect(contains(page, (p) => p.title === "Display")).toBe(false);
  });
});

  it.each([1195, 938])("offers firmware-evidenced image uploads for board %i", (id) => {
    const page = DevicePage({ device: {
      spec: devices.find((d) => d.id === id)!, path: "test", deviceId: id, link: "cable",
    } as unknown as ConnectedDevice });
    expect(contains(page, (p) => p.type === "file")).toBe(true);
  });
