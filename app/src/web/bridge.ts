// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
// The browser build's src/lib/bridge.ts. The same core runs as wasm and
// takes the same method calls; what differs is what a page has instead of a
// desktop: WebHID's device picker, its own input reports, and downloads in
// place of files. The vite web config aliases "@/lib/bridge" here.

import init, * as core from "../../src-web/pkg/sharkfin_web";
import type { ConnectedDevice, DiscoveredUnknown, ScanResult } from "@/lib/backend";
import { takePicked } from "./file-store";
import { isSettingsCollection, requestFilters, USAGE_PAGE } from "./collections";

export const BUILD: "app" | "browser" = "browser";

let ready: Promise<void> | null = null;

function ensure(): Promise<void> {
  if (ready) return ready;
  const started = init().then(() => {
    // An unplugged board takes its session with it.
    navigator.hid.addEventListener("disconnect", () => core.drop_session());
  });
  ready = started;
  return started;
}

/** One method of the core's table (docs/API.md), the same call the desktop
 * app makes. */
export const call = async <T>(method: string, params?: Record<string, unknown>): Promise<T> => {
  await ensure();
  const out = await core.call(method, params ? JSON.stringify(params) : "");
  return JSON.parse(out as string) as T;
};

let vendorIds: number[] | null = null;

async function knownVendors(): Promise<number[]> {
  await ensure();
  if (!vendorIds) vendorIds = Array.from(core.vendor_ids());
  return vendorIds;
}

/** False on browsers without WebHID (anything but Chromium) and on
 * insecure origins, where the API is hidden. */
export function hidAvailable(): boolean {
  return "hid" in navigator && window.isSecureContext;
}

export async function requestInputMonitoring(): Promise<void> {
  throw new Error("Enable Input Monitoring for your browser in System Settings.");
}

export const openInputMonitoringSettings = requestInputMonitoring;
export async function revealCurrentApp(): Promise<void> {
  throw new Error("Add your browser to Input Monitoring in System Settings.");
}

/** Devices the user has already granted this origin, filtered to the
 * collection the settings protocol lives on. */
export async function grantedDevices(): Promise<HIDDevice[]> {
  if (!hidAvailable()) return [];
  const vendors = await knownVendors();
  const all = await navigator.hid.getDevices();
  return all.filter((d) => isSettingsCollection(d, vendors));
}

/** Open the browser's device picker. Must be called from a user gesture. */
export async function requestDevice(): Promise<boolean> {
  const vendors = await knownVendors();
  const picked = await navigator.hid.requestDevice({
    filters: requestFilters(vendors),
  });
  return picked.length > 0;
}

/** The core answers for the session's board; the page owns the device list,
 * so with no board it hands each granted device over to be identified. */
export const scan = async (): Promise<ScanResult> => {
  const empty: ScanResult = {
    connected: null,
    unknown: [],
    openFailed: false,
    inputMonitoring: null,
    stalled: false,
    keyboardOffline: false,
  };
  if (!hidAvailable()) return empty;
  const st = await call<ScanResult>("scan");
  if (st.connected) return { ...empty, connected: st.connected };

  const devices = await grantedDevices();
  if (st.stalled) {
    // The desktop clears a stall when the device leaves the bus; here that
    // is the granted-device list going empty.
    if (devices.length === 0) {
      core.clear_stall();
    } else {
      return { ...empty, stalled: true };
    }
  }

  const unknown: DiscoveredUnknown[] = [];
  let openFailed = false;
  for (const d of devices) {
    try {
      const info = JSON.parse((await core.connect(d)) as string) as ConnectedDevice;
      return { ...empty, connected: info };
    } catch (e) {
      let deviceId: number | null = null;
      try {
        const f = JSON.parse(String(e)) as { kind?: string; deviceId?: number };
        if (f.kind === "stalled") return { ...empty, stalled: true };
        if (f.kind === "keyboardOffline") return { ...empty, keyboardOffline: true };
        if (f.kind === "openFailed") {
          openFailed = true;
          continue;
        }
        deviceId = f.deviceId ?? null;
      } catch {
        // not a structured failure; fall through as unidentified
      }
      unknown.push({
        path: "webhid",
        productId: d.productId,
        product: d.productName,
        deviceId,
      });
    }
  }
  return { ...empty, unknown, openFailed };
};

// Live travel. The board streams input reports with id 5 on a vendor
// collection the settings node does not carry, so the readers are the
// page's and the core only switches the stream.
let travelDevices: HIDDevice[] = [];
const travelLatest = new Uint16Array(128);
const onTravelReport = (e: HIDInputReportEvent) => {
  const d = e.data;
  if (e.reportId !== 5 || d.byteLength < 4 || d.getUint8(0) !== 0x1b) return;
  travelLatest[d.getUint8(3)] = d.getUint16(1, true);
};
export const travelStream = async (on: boolean): Promise<void> => {
  for (const d of travelDevices) d.removeEventListener("inputreport", onTravelReport);
  travelDevices = [];
  travelLatest.fill(0);
  if (!on) {
    await call<void>("travel_stream", { on: false });
    return;
  }
  const spec = (await call<ScanResult>("scan")).connected?.spec;
  if (!spec) throw new Error("no device connected");
  for (const d of await navigator.hid.getDevices()) {
    if (d.vendorId !== spec.vendorId || d.productId !== spec.productId) continue;
    const carries = (c: HIDCollectionInfo): boolean =>
      (c.usagePage === USAGE_PAGE && c.inputReports.some((r) => r.reportId === 5)) ||
      c.children.some(carries);
    if (!d.collections.some(carries)) continue;
    if (!d.opened) await d.open();
    d.addEventListener("inputreport", onTravelReport);
    travelDevices.push(d);
  }
  if (travelDevices.length === 0) {
    throw new Error("The browser was not given this board's travel reports. Add the keyboard again from the picker.");
  }
  await call<void>("travel_stream", { on: true });
};
export const travelRead = async (): Promise<number[]> => Array.from(travelLatest);

/** A granted board the registry does not know is handed over as a device;
 * the open board needs nothing. */
export const contributionBundle = async (path?: string): Promise<string> => {
  if (path === undefined) return call<string>("contribution_bundle");
  await ensure();
  const [d] = await grantedDevices();
  if (!d) throw "no keyboard connected";
  return (await core.unknown_bundle(d)) as string;
};

function download(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** A page has no files: the config comes back as text and is downloaded. */
export const exportConfig = async (path: string): Promise<string> => {
  const json = await call<string>("export_text");
  const name = path.split(/[\\/]/).pop() || "sharkfin-config.json";
  download(name, json);
  const profiles = (JSON.parse(json) as { profiles: unknown[] }).profiles.length;
  return `saved ${profiles} profiles to ${name}`;
};

/** The dialog shim read the picked file; its text goes to the core. */
export const importConfig = async (_path: string): Promise<string> => {
  const text = takePicked();
  if (text === null) throw "no file was picked";
  return call<string>("import_text", { text });
};
