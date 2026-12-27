// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import type { MacroEvent } from "./backend";

/** The delay every event shares, or null when they differ or there are none. */
export function sharedDelay(events: MacroEvent[]): number | null {
  if (events.length === 0) return null;
  const first = events[0].delayMs;
  return events.every((e) => e.delayMs === first) ? first : null;
}

/** Every event with the same delay. A mouse move stores its delay in one byte. */
export function withDelay(events: MacroEvent[], delayMs: number): MacroEvent[] {
  const ms = Math.min(65535, Math.max(0, Math.round(delayMs) || 0));
  return events.map((e) => ({ ...e, delayMs: e.kind === "mouseMove" ? Math.min(255, ms) : ms }));
}
