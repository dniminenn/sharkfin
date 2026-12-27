// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { decodeGif, gifHoldMs, isGif } from "./gif";

const load = (name: string) =>
  new Uint8Array(readFileSync(fileURLToPath(new URL(`fixtures/gif/${name}`, import.meta.url))));

function fnv(bytes: Uint8ClampedArray): string {
  let h = 0xcbf29ce484222325n;
  for (const b of bytes) h = BigInt.asUintN(64, (h ^ BigInt(b)) * 0x100000001b3n);
  return h.toString(16);
}

const RED = [255, 0, 0, 255];
const GREEN = [0, 255, 0, 255];
const BLUE = [0, 0, 255, 255];
const CLEAR = [0, 0, 0, 0];

describe("decodeGif", () => {
  // 80x56 of noise in 256 colours: the code table fills and the code width
  // grows to twelve bits. Hashes are another decoder's output.
  it("decodes a full code table", () => {
    const gif = decodeGif(load("noise.gif"));
    expect([gif.width, gif.height]).toEqual([80, 56]);
    expect(gif.frames.map((f) => f.delay)).toEqual([7, 12]);
    expect(gif.frames.map((f) => fnv(f.rgba))).toEqual(["42a13f3ea9696ddd", "2c6141173a63c525"]);
    expect(gifHoldMs(gif)).toBe(70);
  });

  // Four frames on a 4x4 canvas: red everywhere, a green centre that is
  // cleared afterwards, two blue corners that are taken back afterwards,
  // then one blue pixel.
  it("composites frames the way the file asks", () => {
    const gif = decodeGif(load("disposal.gif"));
    const px = (frame: number, x: number, y: number) =>
      Array.from(gif.frames[frame].rgba.subarray((y * 4 + x) * 4, (y * 4 + x) * 4 + 4));
    expect(gif.frames).toHaveLength(4);
    expect(px(0, 0, 0)).toEqual(RED);
    expect(px(0, 2, 2)).toEqual(RED);
    expect(px(1, 1, 1)).toEqual(GREEN);
    expect(px(1, 3, 1)).toEqual(RED);
    // The green square was disposed to nothing before frame 2 drew.
    expect(px(2, 2, 2)).toEqual(CLEAR);
    expect(px(2, 0, 0)).toEqual(BLUE);
    expect(px(2, 1, 1)).toEqual(BLUE);
    // The transparent index leaves what was there.
    expect(px(2, 1, 0)).toEqual(RED);
    // Frame 2 was taken back whole.
    expect(px(3, 0, 0)).toEqual(RED);
    expect(px(3, 1, 1)).toEqual(CLEAR);
    expect(px(3, 3, 3)).toEqual(BLUE);
    expect(gif.frames.map((f) => f.delay)).toEqual([5, 0, 30, 1]);
  });

  it("puts interlaced rows back in order", () => {
    const gif = decodeGif(load("interlace.gif"));
    expect(Array.from({ length: 8 }, (_, y) => gif.frames[0].rgba[y * 4])).toEqual([
      0, 30, 60, 90, 120, 150, 180, 210,
    ]);
  });

  it("stops at the limit", () => {
    expect(decodeGif(load("disposal.gif"), 2).frames).toHaveLength(2);
  });

  it("refuses what is not a whole GIF", () => {
    const gif = load("disposal.gif");
    expect(isGif(gif)).toBe(true);
    expect(isGif(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0, 0]))).toBe(false);
    expect(() => decodeGif(new Uint8Array([1, 2, 3]))).toThrow("not a GIF");
    expect(() => decodeGif(gif.subarray(0, 40))).toThrow("cut short");
  });
});

describe("gifHoldMs", () => {
  const hold = (delay: number) =>
    gifHoldMs({ width: 1, height: 1, frames: [{ rgba: new Uint8ClampedArray(4), delay }] });
  it("turns hundredths into the one byte the display takes", () => {
    expect(hold(4)).toBe(40);
    expect(hold(0)).toBe(100);
    expect(hold(1)).toBe(100);
    expect(hold(50)).toBe(255);
  });
});
