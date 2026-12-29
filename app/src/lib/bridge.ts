// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
// How the desktop app reaches the core, and the few things only it has.
// The browser build swaps this one file for src/web/bridge.ts; everything in
// backend.ts is shared.
import { invoke } from "@tauri-apps/api/core";
import type { ScanResult } from "@/lib/backend";

/** Which build is running. Data bundles carry it so a report says where it
 * came from. */
export const BUILD: "app" | "browser" = "app";

/** Every board operation is one method of the core's table (docs/API.md).
 *  The command line and `sharkfin serve` reach the same methods, so the
 *  window can do nothing another program cannot. */
export const call = <T>(method: string, params?: Record<string, unknown>) =>
  invoke<T>("call", { method, params: params ?? null });

export const scan = () => call<ScanResult>("scan");
export const requestInputMonitoring = () => invoke<void>("request_input_monitoring");
export const openInputMonitoringSettings = () => invoke<void>("open_input_monitoring_settings");
export const revealCurrentApp = () => invoke<void>("reveal_current_app");

/** Live travel on a gen2 board by cable: the board streams every key's depth. */
export const travelStream = (on: boolean) => call<void>("travel_stream", { on });
/** The last depth seen per slot, 128 entries in the board's counts (`unitMm` each). */
export const travelRead = () => call<number[]>("travel_read");

/** `path` reaches a discovered board the registry does not know; without it
 * the open board is used. */
export const contributionBundle = (path?: string) =>
  call<string>("contribution_bundle", { path });
export const exportConfig = (path: string) => call<string>("export_config", { path });
export const importConfig = (path: string) => call<string>("import_config", { path });
