// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
// Runs the supplied 2.1.66 driver methods with mocked I/O. No HID access.
// Input: main_5c25f3fa.js formatted with prettier --parser babel.
const fs = require("fs");
const vm = require("vm");
// With --animation it runs the driver's GIF sequence instead of the stills.
const animation = process.argv[3] === "--animation";
if (process.argv.length !== (animation ? 4 : 3))
  throw Error(
    "Usage: node tools/k8-driver-probe.cjs DRIVER_PRETTY_JS [--animation]",
  );
const text = fs.readFileSync(process.argv[2], "utf8");
const helpers = text.slice(
  text.indexOf("    function xDe(e)"),
  text.indexOf("    var TDe ="),
);
const section = text.slice(
  text.indexOf("    var TDe ="),
  text.indexOf("    var TDe =") + 110000,
);
function method(name) {
  const start = section.indexOf('"' + name + '",');
  const tail = section.slice(start);
  const a = tail.indexOf("(function () {");
  const end = tail.indexOf("\n              })(),", a);
  if (a < 0 || end < 0) throw Error(name);
  return tail.slice(a, end) + "\n              })()";
}
const packets = [],
  waits = [];
const ctx = {
  Buffer,
  console,
  gDe: Buffer,
  ns: [],
  Gn: { CheckSumType: { BIT7: 0 } },
  Ss: async (n) => waits.push(n),
  ao: async (path, b, check, relay) => {
    packets.push({ kind: "page", hex: b.toString("hex"), check, relay });
    return true;
  },
};
ctx.e = {
  deviceType: { id: 1055, devAddr: "test" },
  FEA_CMD_GETTFTLCDDATA: 165,
  FEA_CMD_SETTFTLCDDATA: 37,
  FEA_CMD_GET_SCREEN_24BITDATA: 169,
  FEA_CMD_SET_SCREEN_24BITDATA: 41,
  writeFeatureCmd: async (b, check) => {
    packets.push({ kind: "announce", hex: b.toString("hex"), check });
    return true;
  },
  readFeatureCmd: async () => Buffer.from([165, 1]),
};
vm.createContext(ctx);
vm.runInContext(helpers, ctx);
ctx.announce = vm.runInContext(method("getTFTLCDDataRGBImg"), ctx);
ctx.pages = vm.runInContext(method("setTFTLCDDataRGBImg"), ctx);
// drawFrameToKeyboardGIF: every frame shares one rectangle, the announce is
// frame 0's with the total count, and the pages follow frame by frame.
async function gif() {
  const frames = 3,
    delay = 100;
  const args = (frame) => ({
    currentFrame: frame,
    frameNum: frames,
    frameDelay: delay,
    left: 0,
    top: 0,
    right: 128,
    bottom: 128,
    imgDataArr: Array.from(
      { length: 32768 },
      (_, i) => (i * 37 + 11 + frame * 5) & 255,
    ),
  });
  if (!(await ctx.announce("16", args(0)))) throw Error("failed");
  const starts = [];
  for (let frame = 0; frame < frames; frame++) {
    starts.push(packets.length);
    if (!(await ctx.pages("16", args(frame)))) throw Error("failed");
  }
  let hash = 0xcbf29ce484222325n;
  for (const p of packets.slice(1))
    for (const b of Buffer.from(p.hex, "hex"))
      hash = BigInt.asUintN(64, (hash ^ BigInt(b)) * 0x100000001b3n);
  const out = {
    frames,
    delay,
    packetHash: hash.toString(16),
    pages: packets.length - 1,
    announce: packets[0],
    first: starts.map((at) => packets[at]),
    last: packets.at(-1),
  };
  console.log(JSON.stringify(out, null, 2));
}
async function stills() {
  const out = [];
  for (let slot = 0; slot < 5; slot++) {
    packets.length = 0;
    waits.length = 0;
    const args = {
      currentFrame: slot,
      frameNum: 1,
      frameDelay: 0,
      left: 0,
      top: 0,
      right: 128,
      bottom: 128,
      imgDataArr: Array.from({ length: 32768 }, (_, i) => (i * 37 + 11) & 255),
    };
    if (!(await ctx.announce("16", args)) || !(await ctx.pages("16", args)))
      throw Error("failed");
    let hash = 0xcbf29ce484222325n;
    for (const p of packets.slice(1))
      for (const b of Buffer.from(p.hex, "hex"))
        hash = BigInt.asUintN(64, (hash ^ BigInt(b)) * 0x100000001b3n);
    out.push({
      slot,
      packetHash: hash.toString(16),
      pages: packets.length - 1,
      announce: packets[0],
      first: packets[1],
      last: packets.at(-1),
      waits: [...new Set(waits)],
    });
  }
  console.log(JSON.stringify(out, null, 2));
}
(animation ? gif : stills)().catch((e) => {
  console.error(e);
  process.exit(1);
});
