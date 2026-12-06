// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import type { ConnectedDevice, KeySwitch } from "./backend";

const prefix = (id: number) => `sharkfin.switch-history.${id}.`;
export const switchHistoryKey = (d: ConnectedDevice, profile: number): string =>
  `${prefix(d.spec.id)}${JSON.stringify([d.path, d.revision, profile])}`;

/** These are sent values, never a substitute for firmware readback. */
export function loadSwitchHistory(key: string): KeySwitch[] {
  try {
    const values: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    if (!Array.isArray(values)) return [];
    return values.filter((v): v is KeySwitch => {
      if (!v || typeof v !== "object") return false;
      const fields = ["slot", "kind", "travel", "lift", "rtPress", "rtLift", "deadBottom", "dksStart", "mtTimeMs", "snapPartner", "switchType"];
      return fields.every((f) => typeof v[f] === "number" && Number.isFinite(v[f])) &&
        Number.isInteger(v.slot) && v.slot >= 0 && v.slot < 126 &&
        typeof v.rapidTrigger === "boolean" && Array.isArray(v.dksActions) &&
        v.dksActions.length === 4 && v.dksActions.every((a: unknown) => typeof a === "number" && Number.isFinite(a));
    });
  } catch {
    return [];
  }
}

/** Call only after the board accepts a write. Storage failure cannot undo it. */
export function saveSwitchHistory(key: string, keys: KeySwitch[]): boolean {
  try {
    const saved = new Map(loadSwitchHistory(key).map((k) => [k.slot, k]));
    for (const k of keys) saved.set(k.slot, k);
    localStorage.setItem(key, JSON.stringify([...saved.values()]));
    return true;
  } catch {
    return false;
  }
}

export function clearSwitchHistory(id: number): void {
  try {
    for (let i = localStorage.length - 1; i >= 0; i--) {
      const key = localStorage.key(i);
      if (key?.startsWith(prefix(id))) localStorage.removeItem(key);
    }
  } catch {
    // Browser storage may be disabled.
  }
}
