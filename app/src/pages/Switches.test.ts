// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import { beforeEach, expect, it, vi } from "vitest";
import { isValidElement, type ReactNode, type ReactElement } from "react";
import SwitchesPage, { yc500Default } from "./Switches";
import KeyboardView from "@/components/KeyboardView";
import type { ConnectedDevice } from "@/lib/backend";
import devices from "../../src-tauri/data/devices.json";

const state = vi.hoisted(() => ({ calls: 0, preset: 0 as number | null }));
const key = { code: "Escape", text: "Esc", matrixIndex: 0 };
vi.mock("react", async (original) => ({
  ...await original<typeof import("react")>(),
  useState: (initial: unknown) => {
    const i = state.calls++;
    const value = i === 0 ? { format: "yc500", unitMm: 0.1, keys: [{ ...yc500Default(0, 1466), travel: 0.4, rapidTrigger: true }] }
      : i === 1 ? state.preset : i === 4 ? yc500Default(0, 1466) : initial;
    return [value, vi.fn()];
  },
  useEffect: vi.fn(),
  useCallback: (fn: unknown) => fn,
  useRef: (current: unknown) => ({ current }),
}));
vi.mock("@/lib/layout-loader", () => ({ useBoardLayout: () => ({ layout: { keys: [key] }, resolving: false }) }));
vi.mock("@/lib/use-profile", () => ({ useBoardProfile: () => ({ profile: 0 }) }));
vi.mock("@/lib/i18n", () => ({ t: (s: string) => s }));

function elements(node: ReactNode): ReactElement<Record<string, unknown>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, unknown>>(node)) return [];
  return [node, ...elements(node.props.children as ReactNode)];
}
beforeEach(() => { state.calls = 0; });
it.each([0, 1, 2, null, 3])("does not present custom values as preset %s actuation points", (preset) => {
  state.preset = preset;
  const nodes = elements(SwitchesPage({ device: {
    spec: devices.find((d) => d.id === 1466)!, path: "test", deviceId: 1466,
    link: "usb", switches: "global", revision: "1.09",
  } as unknown as ConnectedDevice }));
  const keyboard = nodes.find((n) => n.type === KeyboardView)!;
  const label = (keyboard.props.labelFor as (k: typeof key) => string)(key);
  expect(label).toBe(preset === 3 ? "0.4 RT" : "Esc");
  expect(nodes.some((n) => n.props.title === "All keys")).toBe(preset === 3);
});
