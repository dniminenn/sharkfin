// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it, vi } from "vitest";
import { isValidElement, type ReactElement, type ReactNode } from "react";
import ContributePage from "./Contribute";

const mocks = vi.hoisted(() => ({ contributionBundle: vi.fn() }));
vi.mock("react", async (original) => ({
  ...await original<typeof import("react")>(),
  useState: (initial: unknown) => [initial, vi.fn()],
  useEffect: vi.fn(),
}));
vi.mock("@/lib/backend", () => mocks);
vi.mock("@/lib/layout-loader", () => ({ useBoardLayout: () => ({}) }));
vi.mock("@/lib/i18n", () => ({ t: (s: string) => s }));
vi.mock("@/lib/host", () => ({ host: () => "test" }));

type Element = ReactElement<Record<string, unknown>>;
function find(node: ReactNode, label: string): Element | undefined {
  if (Array.isArray(node)) {
    for (const child of node) {
      const found = find(child, label);
      if (found) return found;
    }
  }
  if (!isValidElement<Record<string, unknown>>(node)) return undefined;
  if (typeof node.props.onClick === "function" &&
      Array.isArray(node.props.children) && node.props.children.includes(label)) return node;
  return find(node.props.children as ReactNode, label);
}

describe("silent board reports", () => {
  it("lets an unidentified board collect USB diagnostics instead of hiding reporting", async () => {
    mocks.contributionBundle.mockResolvedValue("```\nidentify: no answer\n```");
    const page = ContributePage({ device: null, unknown: {
      path: "silent-interface", productId: 0x4003, product: "Akko", deviceId: null,
    }, onCheck: vi.fn() });
    const collect = find(page, "Collect data bundle");
    expect(collect).toBeDefined();
    expect(collect!.props.disabled).toBe(false);
    await (collect!.props.onClick as () => Promise<void>)();
    expect(mocks.contributionBundle).toHaveBeenCalledWith("silent-interface");
    expect(find(page, "Report this board")).toBeDefined();
  });

  it("keeps collection disabled when no device was discovered", () => {
    const page = ContributePage({ device: null, unknown: null, onCheck: vi.fn() });
    expect(find(page, "Collect data bundle")!.props.disabled).toBe(true);
  });
});
