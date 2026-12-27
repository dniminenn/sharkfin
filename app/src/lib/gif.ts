// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
// GIF frames as whole pictures. The browser's own decoder only hands over
// the first frame, so the file is read here.

export interface GifFrame {
  /** The whole canvas after this frame is drawn, RGBA, row-major. */
  rgba: Uint8ClampedArray<ArrayBuffer>;
  /** Hundredths of a second, as the file says. */
  delay: number;
}

export interface Gif {
  width: number;
  height: number;
  frames: GifFrame[];
}

/** A canvas past this is not something a keyboard display needs. */
const MAX_PIXELS = 4096 * 4096;

export function isGif(bytes: Uint8Array): boolean {
  const magic = String.fromCharCode(...bytes.subarray(0, 6));
  return magic === "GIF87a" || magic === "GIF89a";
}

/**
 * Every frame of a GIF, composited. Stops after `limit` frames: the caller
 * knows how many the display holds and has no use for the rest.
 */
export function decodeGif(bytes: Uint8Array, limit = Infinity): Gif {
  if (!isGif(bytes)) throw new Error("not a GIF");
  let at = 6;
  const need = (n: number) => {
    if (at + n > bytes.length) throw new Error("the GIF is cut short");
  };
  const u16 = () => {
    need(2);
    const v = bytes[at] | (bytes[at + 1] << 8);
    at += 2;
    return v;
  };
  const table = (packed: number) => {
    const size = 3 * (1 << ((packed & 7) + 1));
    need(size);
    const colours = bytes.subarray(at, at + size);
    at += size;
    return colours;
  };
  const blocks = () => {
    const parts: Uint8Array[] = [];
    let total = 0;
    for (;;) {
      need(1);
      const n = bytes[at++];
      if (n === 0) break;
      need(n);
      parts.push(bytes.subarray(at, at + n));
      total += n;
      at += n;
    }
    const out = new Uint8Array(total);
    let o = 0;
    for (const p of parts) {
      out.set(p, o);
      o += p.length;
    }
    return out;
  };

  const width = u16();
  const height = u16();
  need(3);
  const screenPacked = bytes[at];
  at += 3;
  if (width === 0 || height === 0 || width * height > MAX_PIXELS)
    throw new Error("the GIF has an unusable size");
  const global = screenPacked & 0x80 ? table(screenPacked) : null;

  const canvas = new Uint8ClampedArray(width * height * 4);
  const frames: GifFrame[] = [];
  let delay = 0;
  let transparent = -1;
  let disposal = 0;

  while (at < bytes.length && frames.length < limit) {
    const kind = bytes[at++];
    if (kind === 0x3b) break;
    if (kind === 0x21) {
      need(1);
      const label = bytes[at++];
      const body = blocks();
      if (label === 0xf9 && body.length >= 4) {
        disposal = (body[0] >> 2) & 7;
        delay = body[1] | (body[2] << 8);
        transparent = body[0] & 1 ? body[3] : -1;
      }
      continue;
    }
    if (kind !== 0x2c) throw new Error("the GIF is damaged");
    const left = u16();
    const top = u16();
    const w = u16();
    const h = u16();
    need(1);
    const packed = bytes[at++];
    const colours = packed & 0x80 ? table(packed) : global;
    if (!colours) throw new Error("the GIF has no colours");
    need(1);
    const minCode = bytes[at++];
    const indices = lzw(blocks(), minCode, w * h);

    // Disposal 3 puts back what was there before this frame.
    const before = disposal === 3 ? canvas.slice() : null;
    const interlaced = (packed & 0x40) !== 0;
    const rows = interlaced ? interlace(h) : null;
    for (let y = 0; y < h; y++) {
      const cy = top + (rows ? rows[y] : y);
      if (cy >= height) continue;
      for (let x = 0; x < w; x++) {
        const cx = left + x;
        if (cx >= width) continue;
        const index = indices[y * w + x];
        if (index === transparent) continue;
        const c = index * 3;
        if (c + 2 >= colours.length) continue;
        const o = (cy * width + cx) * 4;
        canvas[o] = colours[c];
        canvas[o + 1] = colours[c + 1];
        canvas[o + 2] = colours[c + 2];
        canvas[o + 3] = 255;
      }
    }
    frames.push({ rgba: canvas.slice(), delay });

    if (disposal === 2) {
      for (let y = top; y < Math.min(top + h, height); y++)
        canvas.fill(0, (y * width + left) * 4, (y * width + Math.min(left + w, width)) * 4);
    } else if (before) {
      canvas.set(before);
    }
    delay = 0;
    transparent = -1;
    disposal = 0;
  }
  if (frames.length === 0) throw new Error("the GIF has no pictures");
  return { width, height, frames };
}

/** Where each stored row of an interlaced picture belongs. */
function interlace(h: number): number[] {
  const rows: number[] = [];
  for (const [start, step] of [
    [0, 8],
    [4, 8],
    [2, 4],
    [1, 2],
  ])
    for (let y = start; y < h; y += step) rows.push(y);
  return rows;
}

function lzw(data: Uint8Array, minCode: number, pixels: number): Uint8Array {
  if (minCode < 1 || minCode > 11) throw new Error("the GIF is damaged");
  const out = new Uint8Array(pixels);
  const clear = 1 << minCode;
  const end = clear + 1;
  const prefix = new Uint16Array(4096);
  const suffix = new Uint8Array(4096);
  const stack = new Uint8Array(4097);
  for (let i = 0; i < clear; i++) suffix[i] = i;

  let size = minCode + 1;
  let next = end + 1;
  let prev = -1;
  let first = 0;
  let bits = 0;
  let held = 0;
  let o = 0;
  let i = 0;
  while (o < pixels) {
    while (held < size && i < data.length) {
      bits |= data[i++] << held;
      held += 8;
    }
    if (held < size) break;
    let code = bits & ((1 << size) - 1);
    bits >>= size;
    held -= size;

    if (code === clear) {
      size = minCode + 1;
      next = end + 1;
      prev = -1;
      continue;
    }
    if (code === end) break;
    if (prev < 0) {
      if (code >= clear) throw new Error("the GIF is damaged");
      out[o++] = code;
      prev = first = code;
      continue;
    }
    const incoming = code;
    let top = 0;
    if (code >= next) {
      if (code > next) throw new Error("the GIF is damaged");
      stack[top++] = first;
      code = prev;
    }
    while (code >= clear) {
      stack[top++] = suffix[code];
      code = prefix[code];
    }
    first = suffix[code];
    stack[top++] = first;
    while (top > 0 && o < pixels) out[o++] = stack[--top];
    if (next < 4096) {
      prefix[next] = prev;
      suffix[next] = first;
      next++;
      if (next === 1 << size && size < 12) size++;
    }
    prev = incoming;
  }
  return out;
}

/**
 * The hold time the display is sent, in milliseconds. One byte, and one
 * value for the whole animation, so the first frame's delay stands for all
 * of them. A file that says 0 or 1 means "as fast as you can", which
 * browsers play at a tenth of a second.
 */
export function gifHoldMs(gif: Gif): number {
  const cs = gif.frames[0]?.delay ?? 0;
  return Math.min(255, cs <= 1 ? 100 : cs * 10);
}
