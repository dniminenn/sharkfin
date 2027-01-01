# ROYUAN keyboard HID protocol

64-byte HID feature reports on the vendor collection. Two command families
share opcodes that mean different things. Resolve the family from the
device record, never from the USB product ID.

sharkfin speaks a subset of this and never flashes firmware. Nothing here
is needed to use the app.

Evidence markers:

| | |
|---|---|
| **[HW]** | a plugged-in board |
| **[FW]** | read from a named firmware image |
| **[JS]** | vendor host code only, never exercised |

Images cited: `2268_v309` (X65HE, gen2), `1379 v108_oledv104` (EPOMAKER
RT100, yc500), `1723 v102_oledv103` (EPOMAKER Dynatab75X-UK, yc500),
`1996 v113_oledv102` (yc3121), `2454 v413_oledv111` (Keydous NJ81-CP,
gen2), `2730 v115_oledv108` (AttackShark K86, yc3123), `2936
v113_oledv106` (Hator HTK4100UA, yc3123). Bootloader: first 20 KB of the
1724 image, load `0x01000000`.

## Transport

| | |
|---|---|
| Collection | usage page `0xFFFF`, usage `2`; the Akko ACR75 v2 (device 606) reports usage `1` on the same page **[HW]**, and the vendor's own driver filters for both **[JS]**. The Akko 5075B Plus-S in Mac mode (device 1033, `05ac:024f`) has no vendor collection and answers on its keyboard collection, usage page `0x01` usage `6` **[HW]** (issue #58); the vendor's driver carries the same exception **[JS]**. Feature reports on a keyboard collection pass Chromium's protected-report rule; input and output reports would not. |
| Reports | 64 bytes, feature, report ID 0, both directions |
| Akko 3098B | Device 69, `3151:4002`: settings on interface 0, keyboard collection `0x01:0x06`. Interface 1 has a vendor `0xFFFF:1` collection with input report ID 5 only, no feature report: the travel stream under Magnetic switches. Identify `0x8F` works without `0xFD`; reads match yc500 **[HW]**. This USB ID is shared with other boards, so check the report descriptor before using their interfaces. |
| Akko 5108B Plus ISO | Issue #137 reports `3151:4003`, interface 0 keyboard and interface 1 HID. Discovery includes its interface 0 keyboard collection only when its descriptor exposes report ID 0 with 64 feature bytes. The report contains no identify reply or read sweep; protocol and successful connection remain unconfirmed. |
| Link | wired USB, or the 2.4 GHz receiver through the relay below. Not every receiver relays: the Typhoon Ultimate TKL's (device 2045) does not **[HW]**. Bluetooth does not expose the collection **[HW]** |

USB VID `0x3151` is common. Other vendor IDs occur. They are not part of
the HID layout.

The ADX MK0620 report in issue #98 answers every probe with the request
bytes except byte 3 set to `FF`. Its `8F 00 00 FF 00 00 00 70`, followed
by zeros, is rejected as an identification response, not registered as
device `16711680`. This does not establish its protocol family.

GET replies echo the opcode in byte 0, except bulk page reads (keymatrix,
Fn layer, macro, userpic), which return raw page bytes. **[HW]**

### 2.4 GHz receiver

The receiver (`3151:4011` on an X86) enumerates the same collection. It
answers its own opcodes itself and relays anything else to a selected
device. **[HW]** Receiver opcodes are Bit7. Their replies do not echo the
opcode.

| opcode | | |
|---|---|---|
| `0xF7` | status | reply below |
| `0xF6` | select relay target | `[0xF6, 10]` keyboard **[HW]**, `5` mouse, `13` both **[JS]** |
| `0xFC` | release a relayed reply for reading | bare opcode **[HW]** |
| `0xF1` | none | unsupported on `4011`, replays the previous reply **[HW]** |
| `0xF0` | none | unsupported on `4011`, replays the previous reply **[HW]** |
| `0xFB` | not a version | answers, but the value follows link state **[HW]** |

The vendor reads a receiver's own versions with `0xF0` for USB and `0x80`
for RF, both decoded `(reply[2]<<8) | reply[1]`, and both gated on
`company == "cherry"` **[JS]**. On a `3151:4011` all three rows above were
round-tripped against a `0xF7` baseline taken immediately before each, with
two nonsense opcodes as controls. `0xF0` and `0xF1` replayed the baseline.
`0xFB` returned `00 64 00 01 00` with the keyboard offline and
`00 64 01 01 00` with it online, so it carries link state, not a version.
`0x80` sent to the receiver is relayed to the keyboard and returns the
keyboard's revision. A receiver's own RF version is not readable on
non-Cherry hardware.

Status reply:

| byte | |
|---|---|
| 0 | `1` when a relayed reply is waiting **[HW]** |
| 1 | keyboard battery, percent **[HW]** |
| 2 | mouse battery **[JS]** |
| 3 | keyboard online when `0` **[HW]** |
| 4 | mouse online when `0` **[JS]** |
| 5 | `1` when the receiver will accept a command to relay **[HW]** |
| 6 | `1` keyboard, `2` mouse, `3` both **[HW]** |
| 7, 8 | RF boot flags: both `1` in boot, both `0` done **[JS]** |

Relayed exchange **[HW]**:

| step | |
|---|---|
| 1 | poll `0xF7` until `[5] == 1` |
| 2 | `[0xF6, 10]` |
| 3 | the keyboard packet, with its usual checksum |
| 4 | poll `0xF7` until `[0] == 1` |
| 5 | `0xFC` |
| 6 | GET returns the keyboard's reply, opcode echoed |

The vendor allows five polls of 100 ms at steps 1 and 4 and pauses its
two-second status loop around each exchange. **[JS]** A reply is ready
about 100 ms after the send, and the receiver accepts the next packet
about 70 ms after a write. **[HW]**

Without step 2 a keyboard packet is dropped and a keyboard GET returns
the receiver's previous reply. A SET leaves no reply waiting.

Round-tripped through the relay on an X86 (yc500), each write read back
and restored **[HW]**:

| | |
|---|---|
| reads | `0x8F`, `0x80`, `0x85`, `0x86`, `0x87`, `0x89` pages, `0x8B` pages, `0x91`, `0x92`, `0x97` |
| writes | `SET_LEDPARAM`, `SET_PROFILE`, `SET_KEY_ONE`, `SET_MACRO` pages, `SET_DEBOUNCE`, `SET_SLEEPTIME`, `SET_KBOPTION`, `SET_AUTO_OS` |
| by eye | `SET_USERPIC`, seven pages, shown by mode 13 |
| not sent | `SET_SLEDPARAM`, screen frames (the X86 has neither), reset |

sharkfin sends screen frames and reset by cable only. The vendor's own app
disables picture upload in wireless mode. **[JS]** The keyboard itself does
not care: in the RT100 and X85PRO images, reports from the radio link and
from USB are copied into one buffer and dispatched through one tree, and the
announce and page handlers exist once each and test no channel. **[FW]**

`SET_KEY_ONE` through the relay lands only when its profile byte names
the active profile; aimed at another profile it changes nothing. **[HW]**
The stall cadence over the relay is not measured.

## Checksums

`0xFF - (sum & 0xFF)`. **[HW]**

| mode | covers | stored at | used by |
|---|---|---|---|
| Bit7 | 0..=6 | byte 7 | app-mode commands other than the two below |
| Bit8 | 0..=7 | byte 8 | `SET_LEDPARAM`, `SET_SLEDPARAM` |
| none | | | USB boot data path. OLED/TFT data reports. **[JS]** **[FW]** |

yc3123 keyboard firmware checks Bit7/Bit8 with this same split before
dispatch (`2730` at `0x133b0`, `2936` at `0x1357c`). **[FW]**

## Families

Two command sets. Opcodes collide: yc500 `SET_KEYMATRIX` is gen2
`SET_KBOPTION`, yc500 `SET_KBOPTION` is gen2 `SET_DEBOUNCE`, yc500
`SET_DEBOUNCE` is gen2 `SET_SLEEPTIME`. A misaddressed write lands on a
live register.

| command | yc500 | gen2 | payload |
|---|---|---|---|
| identify | `0x8F` | same opcode | same |
| revision | `0x80` | zeros over the cable; identify bytes 7..9 instead | see Other |
| LEDPARAM set/get | `0x07`/`0x87` | same opcode | same |
| SLEDPARAM set/get | `0x08`/`0x88` | same opcode | same |
| USERPIC set/get | `0x0C`/`0x8C` | same opcode | **different header** |
| FN set/get | `0x10`/`0x90` | same opcode | **different shape** |
| macro get | `0x8B` | same opcode | same |
| auto-OS set/get | `0x17`/`0x97` | same opcode | same |
| reset | `0x02` | `0x01` | bare opcode |
| profile set/get | `0x05`/`0x85` | `0x04`/`0x84` | same shape |
| keymatrix set/get | `0x09`/`0x89` | `0x0A`/`0x8A` | **different shape** |
| debounce set/get | `0x11`/`0x91` | `0x06`/`0x86` | value at a different byte |
| sleep set/get | `0x12`/`0x92` | `0x11`/`0x91` | GET offset differs |
| options set/get | `0x06`/`0x86` | `0x09`/`0x89` | yc500 bitfield; gen2 decoded fields, meanings unestablished |
| macro set | `0x16` | `0x0B` | same shape |
| single-slot key write | `0x13`/`0x15` | via keymatrix opcode | |
| report rate | absent **[JS]** | `0x03`/`0x83` GET **[HW]** | |

GET opcodes in both columns **[HW]**. Flash maps, commit rules, handler
addresses and write shapes that name an image stay **[FW]**.

## Identify [HW]

`0x8F` → `[0x8F, id:u32 LE, …]`.

## Keymap

128 slots × 4 bytes = 512 per layer. Reads are eight raw 64-byte pages,
indices 0..7.

### yc500 [HW]

| | layout |
|---|---|
| read `0x89` | `[profile, page]`, page 0..7, raw 64-byte replies |
| Fn read `0x90` | `[profile, page]`, same |
| write slot `0x13` | `[profile, slot]`, value at bytes 8..12 |
| Fn write `0x15` | `[profile, slot]`, value at bytes 8..12 |
| bulk `0x09` **[FW]** | `[profile, 0xF8, 1, page]` + 56 bytes at 8, 9 pages, commit on page 8 |
| Fn bulk `0x10` **[FW]** | same shape |

`0x13` writes the profile the board is on, not the one its profile byte
names. In the X85PRO image (1724, v104) the commit task at `0x010228A4`
addresses `0x01040100 + (active << 9) + slot × 4` from the board's own
state. **[FW]** sharkfin sends it only for the active profile. A restore
writes the base layer of the active profile and names the other profiles
that differ from the file; it does not switch profiles. `0x15` honours its
layer byte. **[FW]**

The same image checks none of these, so sharkfin refuses them before
sending:

| field | past its range |
|---|---|
| `SET_PROFILE` profile | stored and reported back: `05 07` on a 3-profile board answers 7 |
| `0x13` slot | slot 200 lands in the next profile's table |
| `SET_LEDPARAM` effect | indexes four 32-entry arrays; 32 and up overrun them into the report buffer |

**[FW]**

The bulk loop sends 9 × 56 = 504 of the 512 bytes; slots 126..127 never
transmit. `594_v310` stores each page at `page × 56` and sets the commit
flag on page 8 (handlers `0x19c0a`, `0x19a74`). **[FW]**

Not every yc500 image has the single-slot writes. `594_v310` dispatches
(`0x19dbc`) through a 19-entry table for `0x00..0x12` and a 20-entry table
for `0x7f..0x92`; `0x13` and `0x15` fall to the default, which drops the
packet. `459_v307`, `620_v304`, `668_v305` and `695_v308` have the same
two tables. Boards with `bulkKeymap` in the registry write whole layers
on `0x09`/`0x10` instead. Any other plain yc500 board is switched to the
upload for the session when a single-slot write does not read back after
three looks; the switch is inferred from the miss, not evidenced per board.
Magnetic boards, sub-layers and slots 126..127 are refused instead.

`1991_v103` (Akko MU02) has them: its dispatcher (`0x1c77e`) goes through a
23-entry table for `0x00..0x16`, where `0x13` reaches `0x1c386` and `0x15`
reaches `0x1c310`. **[FW]**

The Akko 3098B (69, firmware 2.11) ignores both single-slot writes.
Base and Fn bulk uploads changed slot 101 to F24 and read back, then
restored the original layers. All four profiles' base and Fn tables
matched their backups after the test. **[HW]**

On yc500, `0x8A` (the gen2 keymatrix GET) answers all `0xFF`, not an
echo. **[HW]** 1379 reads only the profile byte from a fixed table at
`0x23C18`. **[FW]**

### gen2

| | layout | |
|---|---|---|
| read `0x8A` | `[profile, 0xFF, page, os]`, page 0..7, raw 64-byte replies | **[HW]** |
| write slot `0x0A` | `[profile, slot, 0, 0, apply, os]`, value at 8..12 | **[FW]** |
| write bulk `0x0A` | `[profile, 0xFF, page, len, last, os]` + ≤56 bytes at 8, 10 pages | **[FW]** |
| Fn read `0x90` | `[os, profile, 0xFF, page]` | **[FW]** |
| Fn write `0x10` | `[os, profile, slot]`, value at 8..12 | **[FW]** |

`0xFF` in the sentinel byte selects bulk; any other value is a slot
index. `os` is the host layer: 0 win, 1 mac, 2 android, 3 ios.

`last` sets the commit-to-flash bit. On `2268_v309`, storage is
`0x08028800 + profile×2048 + layer×512 + slot×4` (four layers per
profile). Overwriting a slot holding Fn (`[0x0A,0x01,0,0]`) is
permitted. **[FW]**

A yc500-shaped write on this opcode is a different register. See Families.

### Slot values

| byte 0 | meaning | bytes 1..3 |
|---|---|---|
| `0x00` | HID usage | `[0, usage, 0]`; combos use bytes 1 and 3 |
| `0x01` | mouse button | |
| `0x03` | consumer usage | `[0, lo, hi]`; Vol+ = `[3,0,0xE9,0]` |
| `0x09` | macro | `[mode, index, 0]`; 0 repeat, 1 toggle, 2 hold |
| `0x0A` | special | `[1,0,0]` Fn, `[12,0,0]` power save, `[17,0,0]` Caps LED Swap |
| all zero | Fn layer: fall through to the base layer. Base layer: the key is dead | |

Which physical key is which slot is per board, not this protocol.

## Lighting

Opcode shared. Packet **[HW]**.

`SET_LEDPARAM 0x07` (Bit8) / `GET 0x87`:

```
[op, mode, speed, brightness, (option<<4)|flags, R, G, B, ck8]
```

- Speed is a frame divider, inverted from the host's 0..4 scale. yc500
  takes 1..5: host 0 → wire 5, host 4 → wire 1 **[HW]**. gen2 takes 0..4:
  host 4 → wire 0. The 2268 renderer (`0x080083e8`) counts frames up to
  the byte before it advances, so 0 advances every frame and is the
  fastest; the vendor's gen2 class never sends 5 **[FW]**. Brightness
  direct, 0..4 on most boards; the light table says where it is wider.
- Flags nibble: `7` fixed colour, `8` rainbow on most boards. Modes 22/23
  invert it (`0` rainbow, `4` fixed). Some boards read the two the other way
  round, and it splits inside both families, so it is per board and not per
  family. Their renderers dispatch the nibble the same way, a `cmp #6` for
  the preset indices and then the two values by exact compare, one branch
  painting the colour the packet carried and the other walking its own, so
  which is which can be read off any image. 33 of the 133 boards whose
  published firmware could be read have `7` rainbow, `8` fixed, mostly Akko
  and MonsGeek but also the AttackShark X65HE and the Keydous AJ68-CP; they
  are listed in `data/led-flags.json`. **[FW]** The vendor driver carries
  the same fact as a constant pair on each board's class (`DAZZLE`,
  `NORMAL`); `data/led-flags.vendor.json` lists it for 1287 boards and it
  agrees with every firmware verdict but the X65HE's. Boards without
  published firmware take it from there. **[JS]**
- A third reading, on the oldest lineage (the vendor's `yzw` records):

  | nibble | MK680 (150, v207) |
  |---|---|
  | 0..5 | preset table at `0x0101BC80`: red, green, blue, orange, magenta, yellow |
  | 6 | rainbow, the palette walk |
  | 7 | the packet's RGB |
  | 8 | no branch |

  The renderers are at `0x0101327C` and `0x01014A6E`; the image is linked
  at `0x01000200`. The SK1 (77, v204), SK3 (119, v206) and MK870 (195 v216,
  1056 v201) images carry the same dispatch, and the MK680's brightness
  table has seven levels, 0..6. **[FW]** The vendor's older driver sets the
  pair on that lineage's base class, 51 boards, and its classes agree with
  all 86 firmware verdicts it shares with `data/led-flags.json`. **[JS]**
  `tools/led_flags.py` does not recognise this dispatch. Two registry boards
  are on it: the GamaKay LK67 (149), by `ledFlagsLow` in its hand-added
  record, and the Swift68 Knob (4037), by its vendor record. The owner's
  swap does not apply to them.
- Akko 3098B (69, firmware 2.11): `7` rainbow, `8` fixed, confirmed by
  the owner. LEDPARAM write/readback and restoration were tested on USB.
  `ledFlagsSwapped: true` in the hand-added record takes precedence over
  the firmware and vendor tables and is reported as hardware evidence. **[HW]**
- Two images read end to end for that. Akko ACR75 v2 (606, firmware 3.03,
  yc500): `0x10145E2` tests 7 into the hue reseed at `0x10145EC` and 8 into
  the packet's RGB at `0x1014602`, where the RT100 (946, v507) has
  `0x10148A2` testing 8 into the reseed at `0x10148AC` and 7 into the RGB at
  `0x10148C2`. Its preset table is red, green, blue, orange, magenta, amber,
  warm white, and its SET handler (`0x1019604`) has no RGB clamp and no mode
  range guard, so it must never be sent a mode above 31. AttackShark X65HE
  (2268, v309, gen2): the SET handler at `0x8010BAE` stores the packet's RGB
  per mode at settings `+130`, the settings copy at `0x800FD9A` masks that
  mode's flags byte (settings `+98`) into the light state at `+30` with the
  frame counter beside it at `+31`, and the renderer at `0x8008446` tests 7
  into the counter walk at `0x8008452` and 8 into the stored RGB at
  `0x80084AE`. Its cycle table holds eight colours: red, green, blue,
  yellow, magenta, cyan, white, orange. **[FW]**
- The edge light reads the nibble the way the same board's backlight does:
  606's side renderer (`0x1016D2E`) tests the same two values the same way
  round as its backlight renderer. **[FW]**
- Mode 13 puts a pattern slot in the option nibble and forces RGB
  `(0,200,200)`. That slot is the gen2 USERPIC slot; yc500 USERPIC has no
  slot byte. Mode 21 zeroes the flags byte.
- White `0xFFFFFF` transmits as `0xFAFAFA`.
- On GET, a flags nibble of 0..6 is a preset-colour index overriding RGB:
  red, orange, yellow, green, cyan, blue, magenta.
- RGB below `0x080808` renders as unlit **[HW]**. Backlight-off is an
  options bit, not a black write.
- Keydous NJ87 (1151, v118, yc500) stores the backlight colour scaled and
  reads it back that way. The edge light is stored verbatim. **[FW]**

  | path | address | operation |
  |---|---|---|
  | dispatch | `0x01023540` | `0x07` and `0x87` through the tables at `0x01023562` and `0x010235AA` |
  | SET `0x07` | `0x01023356` | stores mode, speed, brightness and flags; each of R, G, B as `c * 102 / 255` |
  | GET `0x87` | `0x01022C00` | returns the stored bytes unchanged |
  | SET `0x08` | `0x010232EC` | stores bytes 1..7 verbatim |

  The decompressed `1151_v118.pkg` image is 282912 bytes, SHA-256
  `a1e4e7e32edea7f6c12aaeb2da0ae0806845009d6e39ea6f9661f61f09cfe42b`.
  `ledColourScale: 102` reads each byte back as `ceil(c * 255 / 102)`,
  which stores the same byte when written.

Wire modes, the same numbers in both families' device classes: 1 static,
2 breathing, 3 spectrum, 4 wave (4 dirs), 5 ripple, 6 star dots, 7 flow
(2), 8 key shadow, 9 layers, 10 sine, 11 spring (2), 12 neon (2),
14 radiant, 15 loop (2), 16 colour grid, 17 snowfall, 18 meteor,
19 silent snow, 23 train, 24 endless (2). Modes 13, 20, 21, 22 and 25
need host-side data. Which of these a board has, with its option list and
speed and brightness ranges, is per board: the vendor's light table
(`data/light-layouts.json`, keyed by the record's `lightLayout` name) lists
them **[JS]**. Most boards have 1..19; the Akko V5 HE lineage and its
siblings have 23 and 24 instead of the host-fed ones and only two wave
directions; the MK12 and MK14 take speed and brightness 0..7. Tables for
boards the vendor's current build no longer lists are kept by hand in
`data/light-layouts.extra.json`: the LK67's, from the vendor's older driver.

Caps LED Swap, key function `[0x0A, 17, 0, 0]`, lights that key white
while caps lock is active. No command sets the colour. A per-key pattern
underneath is ignored while the key is lit. **[HW]**

### Timing [FW]

Read from `3708_v507` (H60 Pro, ry5088 gen2, base `0x08000000`; the same
engine in `2305_v305` FUN60 Pro and `2454_v413` NJ81-CP) and `1379_v108`
(RT100, yc3121 yc500, base `0x01000000`; its data section sits `0x200`
earlier in the OTA file than in flash). yc500 renders on a 5 ms tick.
gen2 runs one lighting step per 125 µs tick, and a step lights one LED.

| | gen2 | yc500 |
|---|---|---|
| clock | 12 MHz × 72 / 4 = 216 MHz (`0x080014ea`); timers count at 1 MHz | |
| tick | timer `0x40001000`, period `0x7c`, prescale `0xd7` (`0x0801939c`): 125 µs (FUN60 and NJ81-CP: period `0x7d`, 126 µs). Handler `0x08013d18` bumps a pending count at `0x200103e0`; the main loop calls the dispatcher `0x08008310` (`0x0801707c`), which clears it and runs one step | 1 ms flag at `0x20cc0+0xc`; every 5th sets `+0xd`, main loops (`0x01015bc6`, `0x0101644a`) then run `0x010204da` |
| 5 ms proof | | `0x01015fd6` adds 1 per flag and compares with sleep × 1000 (`0x01016150`) |
| mode table | tbb at `0x0800832e`, indexed by the wire mode: 1 `0x0800c0f0`, 2 `0x08008950`, 3 `0x0800a878`, 4 `0x0800cc6c`, 5 `0x0800b544`, 6 `0x0800b2d0`, 7 `0x0800bd14`, 8 `0x0800af14`, 9 `0x08008b98`, 10 `0x0800baf8`, 11 `0x080097a4`, 12 `0x08009bb8`, 13 `0x0800c81c`, 14 `0x08009a04`, 15 `0x0800c9e8`, 16 `0x08008e6c`, 17 `0x0800b01c`, 18 `0x08009f00`, 19 `0x0800a948`, 20 and 22 `0x0800a250` | switch8 `0x0101f666`/`0x0101f6be`; 1 `0x0101f4e4`, 2 `0x0101f294`, 3 `0x0101f214`, 4 `0x0101ef88`, 5 `0x0101eefe`, 6 `0x0101ed28`, 7 `0x0101eae0`, 8 `0x0101e998`, 9 `0x0101e56c`, 10 `0x0101e47e`, 11 `0x0101e0d8`, 12 `0x0101df98`, 14 `0x0101ee74`, 15 `0x0101e23a`, 16 `0x0101dd32`, 17 `0x0101da6a`, 18 `0x0101dbcc`, 19 `0x0101e6f6` |
| per-mode store | config `0x2000f328`: `+8` mode, `+0x22` speed[32], `+0x42` brightness[32], `+0x62` flags[32], `+0x82` rgb[32][3] (`0x08014374`) | config `0x21cc0`: `+0x1a` mode, `+0x40` speed[32], `+0x60` brightness[32], `+0x80` flags[32], `+0xa0` rgb[32][3] (`0x010249fa`) |
| framebuffer | 6 rows × 24 columns × 4 bytes at state `+0x98` | 6 rows × 18 columns on this board |
| presets, flags 0..7 | `0x0801cf10`: red, `ff7f00`, yellow, green, cyan, blue, magenta, white | `0x1036910`: red, `ff8000`, yellow, green, cyan, blue, magenta, white |

gen2 speed: render state `+0x23` holds `s` = wire + 1 (`0x08014aac`).
Wash effects walk a 6 × 16 grid (Neon 6 × 24) one cell every `s` ticks.
Per-key effects walk the board's LEDs one a tick: 61 on the H60 Pro and
FUN60, 80 on the NJ81-CP. Faders bounce a level (`0x08007010`); the hue
walker crosses R to G to B to R, 765 a turn (`0x08007062`). Rules in
ticks:

| mode | rule |
|---|---|
| 2 breathing | grid; level 0..255 by 3 a visit |
| 3 spectrum | grid; hue +3 a visit |
| 4 wave | grid; level 0..100 by 4, columns 8 apart; rainbow hue +6, columns 24 apart |
| 11 spring, 15 loop | grid; level 0..100 by 4; rainbow hue +6 |
| 12 neon | 6 × 24 grid; level 0..100 by 4; rainbow hue +6 |
| 16 colour grid | keys, one every `s` ticks; level by 0..8 at random, new colour when dark |
| 5 ripple, 7 flow, 14 radiant | event every `200 + 200s` |
| 6 star dots, 17 snowfall | event every `250 + 250s` |
| 9 layers | script step every `100 + 100s`; rests 10000 |
| 10 sine | event every `500 + 250s` |
| 18 meteor | event every `150 + 150s` |
| 6, 7 | keys fade by `6 - s` a visit |
| 8 key shadow | lit while held, then fades by `6 - s` a visit |
| 9 | keys fade by 14 a visit |
| 10, 17, 18 | keys fade by `14 - 2s` a visit |
| 14 | keys fade by `10 - s` a visit |

yc500 speed: each mode's apply routine reads its own six-word table by
wire `w` (0..5), all consecutive from `0x10362c4`. Breathing scales each
channel to `colour << 8 × pct / 100` with pct from `[0, 25, 50, 75, 100]`
(`0x10362bd`) by brightness, divides by the ramp to get the per-step
increment, and holds 20 steps at each end. Wire 6 and up read into the
next table, which is the out-of-range speed the X86 renders faster.

| mode | table | w = 0..5 | meaning |
|---|---|---|---|
| 2 breathing | `0x10362c4` | 10 40 60 80 100 200 | frames per ramp |
| 3 spectrum | `0x10362dc` | 5 4 3 2 1 0 | hue step every 2 frames; 0 stands still |
| 4 wave, 11, 12, 15 | `0x10362f4` … | 5 4 3 2 1 0 | hue step + 1 per frame, per column |
| 5 ripple, 14 radiant | `0x103630c` | 5 7 9 11 13 12 | frames per step |
| 6 star dots, 7 flow | `0x103634c` | 5 10 15 20 25 12 | frames per step |
| 9 layers | `0x1036394` | 2 3 5 7 9 11 | frames per script step |
| 10 sine | `0x10363b4` | 5 7 10 14 17 20 | frames per step |
| 16, 18 | `0x103641c` | 2 2 2 2 2 2 | frames per step |

The hue walker (`0x0102075c`) ramps one channel by the step to 255 then
the next, six ramps per turn. Layers (mode 9, stepper `0x0101e56c`) plays
a script: a count table at `0x1035dac` (per step, 255 = pause five steps
and change colour, 0 = rest 25 steps and restart) and a row-column list at
`0x1035c64` on a 6 × 18 grid. Sine (mode 10, `0x0101e47e`) births one
dot per step on a row from a 30-entry table and runs it out both ways one
column per step.

### Edge light

Same byte layout as LEDPARAM. Speed is **not** inverted.

Modes: 0 off, 1 static, 2 breathing, 3 neon (forces the rainbow nibble),
4 wave, 5 snake.

`GET 0x88` is answered on a board with no edge LEDs. **[HW]** Presence
is not that reply; it is the device record.

## Profiles

GET returns the current index in `reply[1]`, zero based. SET writes one
byte. There is no command for how many profiles exist.

| | SET | GET |
|---|---|---|
| yc500 **[HW]** | `0x05` | `0x85` |
| gen2 **[HW]** | `0x04` | `0x84` |

Switch to a profile before writing its keymap. A SET of the other
family's opcode is a different register.

## Settings

### Debounce

Range 1..10. Same offset in SET and GET.

| family | opcode SET/GET | value at byte |
|---|---|---|
| yc500 **[HW]** | `0x11`/`0x91` | 2 |
| gen2 | `0x06`/`0x86` **[HW]** | 1 **[FW]** |

yc500 pads with a zero at byte 1. Sending that shape to gen2 writes
debounce 0.

### Sleep timers

Four u16 LE seconds: sleep BT, sleep 2.4G, deep BT, deep 2.4G.

```
yc500 SET 0x12  bytes 8..15                    [HW]
yc500 GET 0x92  bytes 1..8   (not the SET offsets)  [HW]
gen2  GET 0x91  bytes 8..15                      [HW]
gen2  SET 0x11  bytes 8..15                      [FW]
```

Akko 5075B Plus, device 1042 `v104`, implements the yc500 layout
above **[FW]**. Addresses include the `0x01000000` image base.

| path | address | operation |
|---|---|---|
| dispatch | `0x01023076` | Bit7 checksum; `0x12` through the table at `0x01023098`, `0x92` through the table at `0x010230F0` |
| SET `0x12` | `0x01022B22` | reads four u16 at bytes 8, 10, 12, 14 into RAM `0x21A28`, `0x21A2C`, `0x21A2A`, `0x21A2E`; sets pending flag `0x2047E` |
| GET `0x92` | `0x01022536` | reads those same four RAM values into reply bytes 1, 3, 5, 7 |

The decompressed `1042_v104.pkg` image is 282912 bytes, SHA-256
`afc70808ed20348143a83bc91a8a7e0ebc83eb092252c25227178f1fcfeb50ce`.
This establishes the setter's field layout. Persistence and actual sleep
timing have not been round-tripped on this board.

### Options bitfield, yc500 [HW]

`SET 0x06` / `GET 0x86`. Reply byte 2: `1` Win lock, `2` Mac mode, `8`
WASD swap, `16` backlight off, `32` side light off, `64` keyboard mode,
`128` keyboard lock. Byte 3 Fn matrix flag, byte 4 power save.
Read-modify-write to keep unmodelled bits.

Bit `128` locks the keyboard. The vendor's setter writes Mac mode at bit
1 while its getter reads bit 0. **[JS]**

### Mac modifiers

K86 (2730), `v115_oledv108`, `firmwareFile.bin`. **[FW]**
Addresses use image base `0x01000000`.

| operation | address | behavior |
|---|---|---|
| Read base assignment | `0x0101B320` | Slot = column × 6 + row; load the four-byte entry |
| Transform assignment | `0x0101B330` calls `0x0101AD6C` | Active when `(RAM[0x2162C] >> 1) & 3` is 1 or 2 |
| Fn override | `0x0101B342` calls `0x01013E14` | Runs after the base transformation |
| Modifier press | `0x01014778` | Usages `0xE0..0xE7` set modifier bits, not letter keys |

The modifier transformation requires both the slot and the complete stored
entry to match. At these slots, other assignments, including combos, pass
through unchanged.

| slot | stored entry | effective entry | Mac action |
|---|---|---|---|
| 11 | `00 00 E3 00` | `00 00 E2 00` | Left Option |
| 17 | `00 00 E2 00` | `00 00 E3 00` | Left Command |
| 65 | `00 00 E6 00` | `00 00 E7 00` | Right Command |
| 77 | `00 00 65 00` | `00 00 E6 00` | Right Option |

VGN A75 (1478), `v112_mledv105`, `firmwareFile.bin`. **[FW]**
The caller at `0x01014D44` applies `0x01014C5C` before Fn overrides at
`0x01014D56`. The selected profile's mode field must equal 1.

| slot | stored entry | effective entry | Mac action |
|---|---|---|---|
| 17 | `00 00 E3 00` | `00 00 E2 00` | Left Option |
| 23 | `00 00 E2 00` | `00 00 E3 00` | Left Command |
| 65 | `00 00 E6 00` | `00 00 E7 00` | Right Command |
| 65 | `00 00 E7 00` | `00 00 E6 00` | Right Option |

The Keys page shows effective modifier actions when either board reports
Mac mode. Picker choices retain their stored assignments in parentheses.
Each table applies only to its named board.

The same exact-entry requirement applies. Setup chooses test keys from
the effective assignments on both boards, excluding effective Command
keys because the operating system can intercept them. Stored keymaps
and exported bundles retain the original entries.

### Other

| | |
|---|---|
| Firmware revision | `GET 0x80` → `(reply[2]<<8) \| reply[1]`, rendered as hex **[HW]**. gen2 answers zeros over the cable on every board reported; the vendor's gen2 driver calls `0x80` the RF version and reads the keyboard's version from the identify reply, `(reply[8]<<8) \| reply[7]` **[JS]** **[HW]** |
| Factory reset | yc500 `0x02`, needs ~4 s **[HW]**. gen2 `0x01` **[FW]** (`2268_v309`). Bare opcode. |
| Auto-OS | `SET 0x17 [0\|1]`, `GET 0x97` → `reply[1] == 1` |
| Report rate | gen2 GET `0x83` **[HW]**. SET `0x03` **[FW]**. yc500 vendor setter is a stub returning false **[JS]** |
| gen2 options | `GET 0x89` **[HW]**. Decoded fields at bytes 1..4, meanings unestablished **[FW]** |

Each nibble of the revision pair is a decimal digit, so reply `02 01` is
`0x102` and reads as `102`. The same digits name the firmware package. No
version field in the 377 cached package names holds a hex letter.

## Macros

50 slots × 256 bytes **[HW]**. Opcode differs; packet shape does not.

Write `0x16` (yc500) / `0x0B` (gen2), Bit7, one report per 56-byte page:

| byte | |
|---|---|
| 0 | opcode |
| 1 | slot |
| 2 | page |
| 3 | `56` |
| 4 | `1` on the final page |
| 8.. | 56 payload bytes, zero-padded |

The vendor sends only the prefix of pages that contain a non-zero byte.
**[JS]**

Blob: u16 LE repeat count, then a strictly alternating event/delay
stream.

- key / mouse button: `[code, pressed<<7 \| delay]`, or
  `[code, pressed?0x80:0, delay u16 LE]` when delay is 0 or > 127 ms
- mouse move: `[0xF9, delay, dx i8, dy i8]`
- mouse buttons `0xF0`..`0xF4`; key codes are HID usages `0x04`..`0xEF`
- four zero bytes terminate

Read `0x8B`: `[slot, page]`, pages 0..3, raw 64-byte replies. Read-back
is faithful **[HW]**.

An unused slot reads as zeros **[HW]**. Clearing a slot writes page 0 as
zeros with the final-page flag.

Bind with keymap slot value `[0x09, mode, index, 0]`.

## Per-key colour

`SET_USERPIC 0x0C` uploads RGB triples in matrix order as seven pages
with data from byte 8. The opcode is shared; the header is not.

| byte | yc500 [HW] | gen2 [FW] |
|---|---|---|
| 1 | `0` | slot |
| 2 | length low | `0xFF` |
| 3 | length high | page, 0..6 |
| 4 | page, 0..6 | page length: 56, then 42 |
| 5 | `0` | `1` on the final page |
| total | 384 (128 keys) | 378 (126 keys) |

Display it by selecting light mode 13. On gen2 the mode's option nibble
is the USERPIC slot.

gen2 (`2268_v309`, handler `0x8010db8`): a page is copied only when byte
2 is `0xFF`, staged at page × 56, and committed to flash at
`0x0802f800 + slot × 384` when page 6 carries the final flag. A packet
whose byte 2 is not `0xFF` skips the copy but still triggers the commit.
The firmware bounds-checks neither page nor length.

Four images draw the pattern the same way: slot `column × 6 + row` is an
RGB triple, read from the pattern slot in the option nibble. **[FW]**

| image | renderer | colour reaching the LED |
|---|---|---|
| 2268 X65HE `v309` | `0x800b668` | R, 2/3 G, 1/2 B, scaled by brightness |
| 2782 TAC75 HE `v502` | `0x800c38c` | same |
| 2755 X68MAX `v504` | `0x800c484` | same |
| 3468 H60-Pro `v503` | `0x800c3bc` | each channel squared over the weighted sum (`0x80071b8`), then brightness |

Five slots share one 2 KiB flash page. The 3468 commit (`0x80136c0`)
indexes its page buffer by `slot × 384` with no bound, so the slot byte
stays 0..4. sharkfin writes slot 0 only, and sends the mode switch when
the board is in mode 13 on another slot.

3468 `v503` (handler `0x801337e`): a packet whose byte 2 is not `0xFF`
writes one key, slot at byte 1, key at byte 2, RGB at 8..10. sharkfin
does not send it.

`GET_USERPIC 0x8C` returns stable data that does not reflect writes.
Treat as write-only. **[HW]**

Uploads land in flash. Repeated uploads stall the control endpoint:

| cadence | result |
|---|---|
| 7 reports / 500 ms | endpoint dies after ~13 reports |
| 7 reports / 3 s | 42 reports, still responsive |
| 2 uploads / 5 s, pages 40 ms apart, mode switch 600 ms after | stalled on the second |
| 2 uploads / 10 s, pages 100 ms apart, 2 s settle, no redundant mode switch | survives |
| a restore with 3 profile switches in 8 s, a key write 1 s after each | stalled within a second of the third switch, which had taken effect |
| 3 profile switches, each 4.8 s or more after a key write and 7 s or more before the next | survives |
| key write, options write 0.9 s later, debounce write 400 ms after that | the debounce write timed out after 5 s and the endpoint stalled |
| key write, then options, debounce, sleep and lighting writes: the first 2.2 s after the key, the rest 1 s apart | survives, three restores in a row |

A stalled endpoint fails every report (`ioctl (SFEATURE): Protocol
error`) and does not recover on reopen. The device needs USB
re-enumeration. Individual reports needed ~12 ms spacing. **[HW]**

This cadence is not evidenced on gen2. The gen2 commit-to-flash behaviour
above is.

## Magnetic switches [FW]

Two column formats share the opcodes and packet shapes. Which one a board
has follows its family; whether it has columns at all follows its
firmware.

| | gen2 | yc500 |
|---|---|---|
| images read | 2268 X65HE `v309`, 2116 TITAN68HE `v304`, 3708 SK61HE `v507` | 1618 ER75 `v200`, 1466 K85 `v107` |
| columns | from every image | from firmware 2.00 (`0x80` reply `02 00`); 1.07 has no `0x65` or `0xE5` |
| slots a column | 128 | 126 (21 rows of 6) |
| travel columns | u16 little-endian; one count is 0.1 mm below firmware 3.00, 0.01 mm from 3.00, 0.005 mm from 5.00 **[JS]**. 3708 `v507` doubles 2268 `v309`'s scan constants and travel default **[FW]**; the TK75HE-V2 (`v5`) bottoms out near 810 counts **[HW]** | one byte, tenths, offset by one (below) |
| write evidenced for | `ry5088_` lineage; 2744 Shine60 by owner round trip **[HW]** | `yc3121_` lineage |
| profiles on the wire | as is | `profile * 4 + sublayer` (below) |

Settings are columns, one per sub-op, indexed like the keymap.

| | layout |
|---|---|
| read `0xE5` | `[subop, 1, page]`, Bit7; reply is the raw page, no echo. u16 columns 4 pages of 32 values, byte columns 2 pages of 64 |
| write one `0x65` | `[subop, 0, slot, last]`, Bit7, value at 8 (lo) and 9 (hi) |
| write all `0x65` | `[subop, 1, page, last]`, Bit7, 56 bytes at 8: 28 u16 a page over pages 0..4 (page 4 holds 16), or 56 bytes over pages 0..2 (page 2 holds 16 on gen2, 14 on yc500) |

A yc500 image without the columns stages no reply for `0xE5`: 1724 `v104`
returns its previous reply, and a keymap page left there decodes as travel
on most slots. Read a reply that is no column first (`0x8F`); a board that
returns it for `0xE5` has no columns. It also stores `0x05` unchecked, so
`profile * 4` sent to it leaves it on a profile it does not have. **[FW]**

| sub-op | column | gen2 | yc500 (1618 offset from `0x20c9c`) |
|---|---|---|---|
| 0 | actuation travel | u16 | `0x82d` |
| 1 | release travel | u16 | `0x8ab` |
| 2 | rapid trigger press step | u16 | `0x929` |
| 3 | rapid trigger release step | u16 | `0x9a7` |
| 4 | dynamic keystroke first point | u16 | `0xa25` |
| 5 | mod-tap hold time, 10 ms units | u8 | `0xc9b` |
| 6 | bottom dead zone | u16 | `0xd19` |
| 7 | key mode: bit 7 rapid trigger; bits 0..6 the kind (below) | u8 | `0x7af` |
| 8 | dynamic keystroke actions, four bytes, write one slot only | 4 x u8 | `0xaa3` + n*126 |
| 9 | snap partner slot | u8 | `0xd97` |
| 10 | every key's dynamic keystroke actions, read only, 8 pages | 4 x 128 u8 | 4 x 126 u8, two pages a block |
| 251 | top dead zone, 3708 only | u8 | absent |
| 252 | switch model, the driver's enum (0 Outemu, 7 mechanical, 56 and 57 the TK75 TMR's magnetic pair); the images read apply 0..5 and treat the rest as 0 | u8 | absent |
| 254 | live press travel, read only | u16 | absent |

| kind | meaning |
|---|---|
| 0 | plain |
| 2 | dynamic keystroke |
| 3 | mod-tap: sub-layer 0 held, sub-layer 1 tapped |
| 4 | toggle |
| 5 | toggle, repeating |
| 7 | snap |

Neither handler checks anything else. A bulk page past the column or a
slot past the end writes into the neighbouring column, so the bounds are
the host's job. `last` set on a packet raises a flag; a deferred routine
saves the block to flash and re-runs the apply. Packets without `last`
sit in RAM unapplied and unsaved.

### gen2

2268 handlers: `0xE5` at `0x08006414`, `0x65` at `0x08006770`, save
`0x0800d954`, apply `0x0800dc1c`. 2116 and 3708 match in shape. The save
erases `0x08033800 + profile << 12` and the page after it, programs 4096
bytes from the mode column through a `55 AA` marker, and re-applies. The
apply clamps: travel below 10 becomes 15, a rapid-trigger step of 0
becomes 1, a bottom dead zone above 340 becomes 30. Defaults are 200
travel, 280 release, 50 for both steps and the first point, 30 dead zone,
0 mod-tap time, 255 snap partner.

The vendor's driver reads the version at connect and picks the count
scale from it as in the table above. Eight ry5088 records also send
`0xE6`, a feature list: byte 1 `0xAA`, byte 2 the scale (0 for 0.01 mm,
1 for 0.005, 2 for 0.001), 0.01 assumed on no answer **[JS]**. None of the
three images handles it; the reply is the echoed request.

#### Keymap sub-layers

Each profile holds four 512-byte keymaps. Sub-layer 0 is the keymap; the
kinds above act on 1..3. The RAM copy is `base + sublayer * 512 + slot *
4` (keycode emit `0x0800f9d0`); flash is `0x08028800 + profile * 2048 +
sublayer * 512`.

| | layout |
|---|---|
| write one `0x0A` | `[profile, slot, 0, 0, last, sublayer]`, Bit7, entry at 8..11. Handler `0x08006f10`: byte 6 shifted by 9 picks the block, byte 5 sets the commit flag |
| write all `0x0A` | `[profile, 0xFF, page, len, last, sublayer]` + 56 bytes |
| read `0x8A` | `[profile, 0xFF, page, sublayer]`; handler `0x08010d08` reads `profile << 11 | sublayer << 9` out of flash |

#### Dynamic keystroke (2268 engine `0x0800c8a4..0x0800cccc`)

Two points: the first is sub-op 4, the second sub-op 0. A live travel of
320 counts as the second point when the column says more. Four events, in
order: A press past the first point, B press past the second, C release
past the second, D release past the first. Each of the four action bytes
belongs to a sub-layer and holds one 2-bit cell per event, cell 0 for A.
At an event the engine reads that event's cell and the one before it:

| cell value | at its own event | at the next event |
|---|---|---|
| 0 | nothing | |
| 1 | press, then release after 1..10 ticks (a tap) | |
| 2 | press | release |
| 3 | press | stays down if this cell is 3 too, else released |

D clears every hold. A hold from A to C is therefore `3, 2, 0, 0`; a tap
at B is `0, 1, 0, 0`. The key pressed is the sub-layer's entry for the
slot.

#### Mod-tap (2268 `0x0800d190`, tick `0x0800ee82`)

Sub-layer 0 is the hold, sub-layer 1 the tap. The tick counts while the
key is down and compares against the mod-tap byte doubled
(`0x0800eeaa`). The key pass runs once per tick of timer `0x40000800`,
period 5000 at 1 MHz (start `0x08012e80`, handler `0x08010660`; the same
in FUN60 Pro `2305_v305`), not on the 125 µs lighting tick, so the byte
is 10 ms; released before
that, the tap key is pressed and released. Movement under 0.30 mm is
ignored.

#### Toggle (2268 `0x0800e934`, `0x0800ea70`, tick `0x0800f4fe`)

A press latches sub-layer 0's key down, the next press releases it. Held
past 60 ticks the key acts as plain and releases with the finger. Kind 5
adds a repeat: the latched key is pressed and released every 8..17 ticks
(`0x0800f664`).

#### Snap (2268 `0x0800e228`)

The partner slot is stored as row and column (`slot / 6`, `slot % 6`, apply
`0x0800dd7a`). Pressing a snap key releases its partner if the partner is
down; releasing it presses the partner again if the partner is still held.
Both keys carry kind 7 and each other's slot.

#### Travel stream `0x1B` [FW] [HW]

`0x1B [flag]`, Bit7. Handler 2268 `0x80109ec`, 2116 `0x8012d1e`, 3708
`0x80141c6`: byte 1 is stored to a RAM flag and nothing else is read, so
any nonzero value starts the stream and 0 stops it. Not saved.

While the flag is set, the key scan (2268 `0x800cf96`, 2116 `0x800d56e`,
3708 `0x800eb92` and `0x800f37e`) reports every key past a fixed threshold
on every pass, and once more with travel 0 when the key drops below it.
The threshold is 15 counts on 2268 and 2116, 20 on 3708. Actuation,
release and rapid trigger play no part. On hardware a key held still
sends nothing (below), so the pass also skips an unchanged count; that
compare was not traced.

| offset | |
|---|---|
| 0 | report ID 5 |
| 1 | `0x1B` |
| 2..3 | travel, u16 little-endian, the scan's raw counts |
| 4 | slot, as `0x8A` numbers it |

Sender 2268 `0x8010164`, 2116 `0x8012254`, 3708 `0x8013724`. It writes
the USB input endpoint directly and only while the device is configured,
so the stream is cable only. On the wire it is an input report on the
`0xFFFF:1` collection (Transport, Akko 3098B row) **[HW]**.

The sender holds one report: it stores the five bytes and sets a pending
bit, with no queue. On the TK75HE-V2 the board streams at most 1000 to
2000 reports a second. Up to five keys held together lose nothing. From
six, the host's input queue overflows at its default depth of 32 reports,
and a queue of 512 catches every burst at a 50 ms poll; a USB capture
shows the reports left the board. From about twenty keys the board itself
drops reports, and a key's final travel can go unreported **[HW]**. hidapi
asks Windows for 64 reports and hidraw holds 64; sharkfin reads each
collection on its own thread and keeps a slot's last count until the
board reports it again. A slot that goes quiet is a key held still, not a
release: nothing is sent while travel is unchanged, at the bottom or
anywhere else **[HW]**.

GamaKay TK75HE-V2 (device 3833, `3151:5030`, issue #67) **[HW]**: a burst
while a key moves, nothing while it is held still, 0 on release, keys
pressed together interleaved. Full travel is about 810 counts on that
board: half-hundredths, the scale of its firmware. The counts are the
scan's calibrated reading and pass through no other filter. 810 counts is
4.05 mm, the travel of the switch the firmware was written for, not of the
switch the board ships with, which travels about 3.5 mm. The vendor's tool
caps actuation at 3.3 mm. sharkfin reads the stream for the Switches
page's live view, by cable.

Never sent: `0x1C` and `0x1E` are sensor calibration. On, they zero the
stored travel tables in RAM; off, they save them to flash, so on-then-off
without pressing every key commits zeroed tables. `0x7F 55 AA 55 AA` erases
the keymap block and the switch-settings block and enters the bootloader.

### yc500

1618 handlers: `0x65` at `0x01017de6`, `0xE5` at `0x01018152`, save
`0x01014984`, apply `0x010144bc`, evaluator `0x01014e9c`. Columns are
bytes at the offsets in the table above, 126 slots each. `0xE5` copies
64 bytes from `column + page * 64`, so the second page carries two bytes
of the next column. `last` programs 2048 bytes from the mode column into
`0x01080000 + (profile >> 2) * 0x5000`, re-runs the apply and forces
preset 3.

The apply copies bytes unchanged. The evaluator compares them with live
travel in tenths of a millimetre from the top:

| column | fires when | vendor shows |
|---|---|---|
| actuation, first point, rapid trigger steps | live travel exceeds the byte (`0x01015244`, `0x10152ee`) | `(b + 1) / 10` mm; first point `(b + 2) / 10` |
| release | live travel at or below the byte (`0x1015374`) | `(b + 1) / 10` |
| bottom dead zone | live travel exceeds the byte counts as bottomed out (`0x10152b0`) | `(40 - (b + 1)) / 10` mm from the bottom; the 40 is the vendor's, not the firmware's |

Defaults with no saved block (`0x010144fe`): 18 travel, 28 release, 2
for both steps and the first point, 33 dead zone, 30 mod-tap, 255 snap
partner. Rapid-trigger steps below 2 are read as 2 (`0x01014f80`).

| opcode | |
|---|---|
| `0x1D [preset]` | 0 comfort (18/28), 1 sensitive (3/18), 2 gaming (3, rapid trigger 3/3), 3 the columns. Tables at `0x01014ee4..0x01014f00`. Stored and re-applied, not saved |
| `0x9D` | reply `[9D, preset, 0 x6]` |
| `0x1A` | one record for every key (byte 5 set) or one slot (byte 6). Handler `0x01017d76`, apply `0x010146f2`: 3 mode, 4 travel, 8 release, 9 and 10 steps, 11 first point, 12..15 actions, 16 mod-tap, 25 dead zone. Bytes 1 and 2 are stored and never read. For every key, the mode replaces plain keys and sets only the rapid-trigger bit on dynamic ones. Saves and forces preset 3 |
| `0x9F` | reply of the eight bytes `0x1F` set; unrelated to travel |

1466 (K85 `v107`) has `0x1A`, `0x1D`, `0x9D` and the same apply shape
(`0x01010ad4`) with no `0x65` or `0xE5`, so its settings can be written
and not read. Unknown opcodes are dropped.

Profiles: `0x05`, `0x09`, `0x13` and `0x89` take `profile * 4 + sublayer`
on every magnetic yc500 board (`0x89` reads `base + byte1 * 512`, the
switch block is `slot >> 2`), and `0x85` answers the same number. The Fn
layer opcodes take the profile as is.

#### MOD007PC-CX 1304, v1.18

`1304_v118_mledv102.pkg`, `firmwareFile.bin`, SHA-256
`354026e9a119833c5c37bfe6084248ee4425774076c30d41f61a53bf1034e135`.
Addresses include the `0x01000000` image base.

| path | address | operation |
|---|---|---|
| dispatch | `0x010206C0` | `0x1A` reaches `0x0101FF6A`; no `0x65` or `0xE5` column access |
| settings `0x1A` | `0x0101FF6A` | copies bytes 1..6, 8..16 and 25 to RAM `0x22F83`; queues apply and selects preset 3 |
| apply | `0x0101EDD8` | byte 5 chooses all keys or the slot in byte 6; copies mode, travel, release, rapid-trigger steps, key actions and dead zone into the 126-slot block |
| evaluator | `0x01019644` | compares current travel with the stored actuation byte; the existing tenths scale applies |
| save | `0x0101F1DC` | erases and writes 1536 bytes at `0x01080000 + (profile >> 2) * 0x5000` |
| preset SET/GET | `0x0101FEBC` / `0x0101FE9A` | preset at RAM `0x228C6`, GET returns it at byte 1 |
| load/defaults | `0x0101D864` | factory travel byte 15, release 0, steps 2, first point 2, actions/time 0, dead zone 39 |

The existing board-wide writer matches this packet. Settings cannot be read
back on this revision. The registry's missing magnetic flag hid the controls.
Hardware writes have not been tested on this board.

#### NJ98-CP 1259, v1.30

`1259_v130_oledv112_mledv109.pkg`, `firmwareFile.bin`, 282912 bytes,
SHA-256 `1792fa5218f18aa81912e93a56166962b4056cd8df4021375adf9893cc40cbf2`.
Addresses include the `0x01000000` image base. These findings apply to
this image, not the gen2 NJ98-CP variants.

| path | address | operation |
|---|---|---|
| dispatch | `0x0101B1D2` | low-opcode table at `0x0101B22A`; `0x65` and `0xE5` reach the reject at `0x0101B334` |
| settings `0x1A` | `0x0101AC68` | stores packet bytes 1..6 and 8..16; byte 25 is not read; selects preset 3 and queues apply |
| preset SET `0x1D` | `0x0101AAF2` | stores byte 1 as preset and calls `0x01018BC8` |
| preset GET `0x9D` | `0x0101AAD2` | returns preset at byte 1 and zeroes bytes 2..7 |
| defaults/load | `0x01018BC8` | 126 slots; factory travel byte 13, release 28, rapid-trigger steps 2, first point 2, action bytes 0, time 30 |
| apply | `0x01019A7E` | byte 5 chooses all keys or slot at byte 6; mode at 3, travel at 4, release at 8, rapid-trigger steps at 9..10 |
| single-slot extras | `0x01019C14` | kind 2 copies first point and actions from bytes 11..15; kinds 3, 4 and 5 copy time from byte 16 |
| save | `0x01019C96` | erases then writes 1408 bytes from RAM `0x23658` to `0x01080000`, or `0x01085000` when profile byte equals 4 |

The all-keys path updates mode, travel, release and rapid-trigger steps.
It does not fan out the single-slot extras. Slot 90 has separate travel
and release handling at `0x01019B1C` and `0x01019BB8`; the single-slot
path clamps both bytes to at least 10. The all-keys path takes different
branches and must not be treated as an equivalent loop of single writes.

The existing 1618/1466 controls are not a complete match: their factory
travel byte is 18, and the 1618 record includes a writable bottom dead
zone. This image has no `0x65`/`0xE5` column access and does not consume
that dead-zone field. Its travel scale and supported key modes still
need evaluator evidence before exposing the full switch editor.

| display path | address | operation |
|---|---|---|
| version `0xAD` | `0x0101A376` | queues the OLED version request |
| RGB565 announce `0xA5` | `0x0101A870` | reads length at bytes 4..5, box at 8..11 and an extra byte at 18 |
| RGB565 data `0x25` | `0x0101A8D0` | reads frame at byte 1, page at 4..5, length at 6, data at 8; 56-byte pages |

Panel dimensions and the meaning of announce byte 18 remain unverified.
The presence of these handlers does not establish a screen geometry.

## Destructive opcodes

Live writes. Do not send on an unknown family. Do not send them as a
GET.

| opcode | |
|---|---|
| `0xAC` | flash-chip erase in both families. See Screens. |
| `0x2C` | yc500 display erase, same flag as `0xAC` on the images that were read |
| `0x7F` | USB boot entry, only with trailer `55 AA 55 AA`. See Flashing |
| `0x30` | display-chip boot entry, same trailer. See Flashing |

`0xAD` is a GET of the display's own firmware version. It means the same
in both families. A board that answers has a display; one that echoes
does not. It is not an erase and not boot entry. gen2 boards without a
display answer it with a zero word instead of echoing **[HW]**.

`0xAE` is the same GET for a second chip the vendor's package names call
`mledv`. The gen2 driver reads it on every connect, `(reply[2]<<8) |
reply[1]`, zero for none **[JS]**. sharkfin reads it in the sweep only.

## Screens

Whether the keyboard parses a frame, forwards it, or has no evidenced
parser follows firmware lineage, not family. Geometry is per board, from
the vendor record at `other.screen`: `size.w`, `size.h`, `mode` and
`layer`. Mode `16` is RGB565. Mode `24` is three bytes a pixel (small
LED matrices, not a panel). Nothing may assume a default size.

### Drawing, yc500 [FW]

Device 1055 (Darmoshark K8) draws under the yc500 rules. The
[K8 driver package](https://darmoshark.cn/uploads/DarmosharkK8.zip),
`Darmoshark_setup_2.1.66(WIN20240723).exe`, identifies it as
`yc500_k72_1_soc`. Its `otherSetting` record specifies 128×128, RGB565
and five picture slots. The package contains no firmware, and the update
service returned no firmware for 1055 on 2026-12-11. The evidence is the
driver's own packets for this id and the RT100 image below, whose driver
class shares the K8's display methods. **[JS]** **[FW]**

ZIP SHA-256: `01ddd5f762262edf05c2c34145958bd0ce83dd5a47464e95e42ce62d1bf48554`.

The K8 factory instantiates `gct`, which inherits the display methods from
`TDe`. The RT100 factory instantiates `szt`, with the same inherited methods.
Executing those K8 methods with a mocked transport gives:

| field | driver result [JS] |
|---|---|
| still image | zero-based slot 0..4, frame count 1, delay 0 |
| RGB565 order | column-major, high byte first |
| announce | `0xA5`, 32768 bytes, rectangle `(0,0,128,128)` |
| data | `0x25`, 56 bytes per page, 586 pages, final page 8 bytes |
| checksum | Bit7, receiver relay 0 |
| timing | 100 ms after the ready reply, 1 ms between pages, 500 ms after upload |

Both sharkfin transports retain the 100 ms post-ready pause and use a
5 ms page gap. An owner's K8 answered the announce and took all 586 pages
into slot 1, and pictures show on it
([#161](https://github.com/dniminenn/sharkfin/issues/161)). **[HW]**

`tools/k8-driver-probe.cjs` executes those methods with mocked I/O. The
fixture in `protocol/fixtures/k8-driver.json` records the announce, first
and last page, and an FNV-1a hash over every page for each slot. The Rust
packet builder matches all five complete streams before native checksums.

The included `iot_driver.exe` has SHA-256
`dfae0efd59bbb0197c097083cb60f4f3ae2cc79ee11072864e41be0031da6486`.
Ghidra decompilation establishes the wired host transport:

| native address | operation |
|---|---|
| `0x0059E230` | prepends report ID 0 to the caller's bytes |
| `0x007633A0` | calls `hid_send_feature_report`; rejects failed and short sends |
| `0x00917570` | pads to the HID feature-report length and calls `HidD_SetFeature` |

The PE resources contain icons, version information and a certificate.
They do not contain the keyboard or display firmware. The 2023 installer
uses the same OTA service; its legacy `downloadDevUpgradeFile` route now
returns 404. The current service has no 1055 entry. These host-side
functions do not establish how the K8's on-board firmware handles writes.

Evidenced against two images, one per pixel mode: RT100 (device 1379,
`v108_oledv104`, mode `16`) and Dynatab75X-UK (device 1723,
`v102_oledv103`, mode `24`, a 60×9 matrix). The RT100's dispatch is a
comparison tree at `0x24C00` over a 42-entry jump table at `0x24C2A`.
Decoding that table yields the same opcodes for four commands already
verified on hardware (`0x09` keymap, `0x0C` per-key colour, `0x11`
debounce, `0x12` sleep).

| step | opcode | RT100 handler | Dynatab handler | payload |
|---|---|---|---|---|
| announce, mode 16 | `0xA5` | `0x23F1E` | rejected | `[1]` frame, `[2]` frame count, `[3]` delay, `[4..6]` length u16 LE, `[8..12]` bounding box |
| data, mode 16 | `0x25` | `0x23FB6` | rejected | 8-byte header, `[4..6]` page index, `[6]` page length, data at `[8]`, 56 bytes |
| announce, mode 24 | `0xA9` | rejected | `0x2311C` | as the mode 16 announce |
| data, mode 24 | `0x29` | rejected | `0x231AA` | as the mode 16 data |

Each image implements exactly the pair its vendor record's mode declares
and sends the other pair to its reject entry. The record's mode picks
the pair.

- The RT100's announce returns immediately unless a flag at `+27` is set.
  Poll until `reply[1]` is 1.
- Bytes 12 to 18 are never read, in either image: the box exists only as
  its low bytes, the length only as its u16, and the `layer` byte is
  ignored. A frame past 65535 bytes does not fit that field.
- Device 1996 (`v113_oledv102`) also reads a u16. This is not universal
  across yc3121: K75 V110 reads a u32; see December 2026 board reports.
- The announce erases nothing. It resets counters.
- Page handlers count bytes against the announced length. The RT100's
  takes `[1]` as the slot when the frame count is 1 and checks nothing.
  With a higher count, a page whose `[1]` differs starts the next frame.
  See Animation.

Pixel order **[JS]**: column major, sorted by x then y, RGB565 high byte
first in mode `16`, plain RGB triples in mode `24`.

### Animation, yc500 [FW]

Evidenced against the RT100 (device 1379, `v108_oledv104`): the keyboard
image `firmwareFile.bin` and the display chip image
`firmwareOledFile.bin`. Addresses are raw-image offsets.

One announce, then every frame's pages.

| packet | field | value |
|---|---|---|
| announce `0xA5` | `[1]` | 0 |
| | `[2]` | frame count, 2 or more |
| | `[3]` | hold per frame |
| | `[4..6]` | length of one frame |
| pages `0x25` | `[1]` | frame index |
| | `[2]`, `[3]` | as the announce |
| | `[4..6]` | page index, from 0 in every frame |

Keyboard firmware:

| address | does |
|---|---|
| `0x23F1E`, announce | stores count, hold, length and box, then writes 0 to the stored frame |
| `0x23FB6`, pages | count above 1 and `[1]` differs from the stored frame: passes on the part-filled 4 KiB bank, reloads the announced length, adopts `[1]` |
| `0x26012` | sends the display chip `0x23`: count, hold, length u16, box |
| `0x26130` | sends the display chip each 4 KiB bank as `0x21`, with the frame index |

A second announce would reset the stored frame to 0. The vendor sends one.

Display chip:

| address | does |
|---|---|
| `0x11EDE`, `0x23` | blocks per frame is the length over 4096, rounded up |
| `0x11AD2`, `0x21` | count 1: the frame byte is the slot, 0 to 4. Any other count: store 5, the animation |
| `0x14362`, writer | erases and writes one 4 KiB block per bank. Slot `s` starts at `0x7B7000 + s × 0xE000`. The animation starts at `0x1000` |
| `0x10AB6`, reader | animation frame `n` is at `0x1000 + n × blocks × 4096` |
| `0x11F88`, `0x24` | keeps the box, hold and count of the store just written |
| `0x10CAE` | steps a frame when a tick counter reaches the hold, wraps at the count |

The animation is a sixth store beside the five slots. Sending one
replaces the one before it.

The writer has no upper bound. On the RT100, 141 frames of `0xE000` end
at `0x7B7000`. Frame 142 lands on slot 0. The vendor's cap gives the same
141 **[JS]**:

    stride = (floor(w × h × 2 / 4096) + 1) × 4096
    cap    = min(250, floor((flash − 4096) / stride) − 5)

`flash` is 8 MiB, or 7 where the vendor record's `sevenOrEight` says so.

| board | flash | stride | cap | evidence |
|---|---|---|---|---|
| RT100, 1379 | 8 MiB | 57344 | 141 | display chip image |
| K8, 1055 | 7 MiB | 36864 | 194 | driver only |

The update service has no K8 image and its record names no flash size. The
driver would use 8 MiB. Records of other 128×128 boards say 7, so the K8
is counted against 7. Its driver class shares the RT100's display
methods, and `tools/k8-driver-probe.cjs --animation` runs them for three
frames: `protocol/fixtures/k8-driver-gif.json`. The Rust builder matches
all 1758 pages. An owner's K8 took an animation of 116 frames, 67976 pages
(issue #178). **[HW]**

sharkfin sends animations to these two boards, full panel, by cable, at
the still-picture pace. Every other board is refused in the backend.

The hold is one byte. The vendor sends the GIF's first frame delay in
milliseconds, capped at 255 **[JS]**. The length of the chip's tick is
not established.

Not traced: what makes the keyboard firmware send `0x24`, animation on a
mode `24` panel, and any yc500 image other than the RT100's.

### Drawing, yc3123 [FW]

yc3123 boards sit in the gen2 family. The keyboard firmware parses
frames itself. Evidenced against two images: AttackShark K86 (device
2730, `v115_oledv108`) and Hator HTK4100UA (device 2936,
`v113_oledv106`), both 240×135 mode `16`. Addresses below are 2730 then
2936. The vendor record names them by `internalName` prefix `yc3123_`.

The dispatcher (`0x22174` / `0x23f3c`) verifies the checksum (`0x133b0` /
`0x1357c`) before dispatching: Bit7/Bit8 as in Checksums. A failed packet
is rejected. The verifier is called on the buffer at offset 2, so packet
index = buffer offset - 2 for everything below.

| step | opcode | 2730 | 2936 | payload |
|---|---|---|---|---|
| announce | `0xA5` | `0x120dc` | `0x121f0` | as yc500, plus: length u32 from `[4]`, `[5]`, `[16]`, `[17]`; box high bytes from `[14]`, `[15]` |
| data | `0x25` | `0x12b6c` | `0x12ccc` | as yc500: `[1]` frame, `[4..6]` page index u16 LE, `[6]` page length, data at `[8]`, 56 bytes |

Both images reject `0xA9`/`0x29`, matching their records' mode `16`. Two
yc3123 records declare mode `24`; no image evidences that pair.

Pages stream through ten 4096-byte RAM banks with the announced length as
a countdown. Duplicate and out-of-order pages are dropped. The frame
goes to flash.

Both announce handlers return without doing anything unless a firmware
internal byte is set (`0x204e3` / `0x204e4`), written by display-init
routines and by no host command found. A frame sent while it is clear is
silently ignored. Poll the announce; treat silence as failure. The
vendor uploader polls `reply[1] == 1` up to ten times at 100 ms. **[JS]**
Replies echo the opcode at byte 0.

Pixel order **[JS]**: same as yc3121, with the announce builder writing
the u32 length split the firmware reads.

`0x2C` and `0xAC` set the same flag (bit 0 of `0x20166`). `0xAC`
additionally preloads the `AA AA 55 55` reply.

### Drawing, ry5088 gen2 [FW]

The keyboard forwards the frame to a display chip. That chip parses the
host layout. Evidenced from both ends: keyboard image 2454
(`v413_oledv111`, dispatch `0x152A0`) and `firmwareOledFile.bin`, load
`0x01000000`.

Keyboard link frame:

| offset | meaning |
|---|---|
| `[0]` | `0x55` sync |
| `[1..2]` | length u16 LE, counting the type byte, payload and checksum |
| `[3]` | type |
| `[4..]` | payload |
| `[3+len]` | checksum, `sum` of bytes 1 to `3+len-1` |

| host opcode | builder | type | payload |
|---|---|---|---|
| `0xA5` announce | `0x15A48` | 3 | host packet `[0..11]` |
| `0x25` data | `0x159E2` | 4 | host packet `[0..63]`, `[0]` replaced |

The chip validates the frame at `0x10149DA` and dispatches on the type at
`0x10148CA` through a jump table at file offset `0x148F0`. Type 3 reaches
the announce handler at `0x101460C`, type 4 the page handler at
`0x1014476`. Those handlers read `[1]` frame, `[2]` count, `[3]` delay,
`[4]`,`[5]` length u16, `[8..12]` the box; pages `[4]`,`[5]` page index,
`[6]` page length, data at `[8]`, 56 bytes, streamed through ten
4096-byte banks.

For a still picture the vendor's uploader puts the slot the user chose
in `[1]`, zero-based over the record's `layer` count, with `[2]` set to
1; the keyboard's own keys pick which slot is shown. **[JS]**

The keyboard copies only twelve bytes for the announce, so the chip never
sees `[16]`,`[17]` and the length is a u16. The box is read from its low
bytes and turned into a size by subtraction, so a panel over 255 px in
either direction arrives at the wrong size.

The 2454 dispatcher has no `0x29` or `0xA9` case. That is this lineage,
not gen2 as a whole.

Both link builders test a busy bit and, when it is set, drop the frame
without telling the host. The bit clears when the transfer completes. The
vendor uploader spaces pages; that gap is not otherwise evidenced. **[JS]**

Other gen2 lineages (`ry6602`, `ry6609`, `pan1086`): no keyboard image
was read. A shared family is not evidence that they parse these packets.

### `0xAC` and `0x2C` [FW]

Treat `0xAC` as flash-chip erase in both families. On gen2 it erases
every picture and takes about 55 seconds.

RT100 (1379, `v108_oledv104`), keyboard image. Both opcodes set one flag,
bit `0x20` at `0x2050C+2`.

| address | does |
|---|---|
| `0x239C2`, `0xAC` | writes `AA AA 55 55` to reply bytes 1 to 4, sets the flag. Reads no payload |
| `0x23F08`, `0x2C` | sets the flag, prepares no reply |
| `0x25CA0` | with the flag set: sends the display chip `0x25`, length 2, clears the flag |

Display chip image:

| address | does |
|---|---|
| `0x120E0`, `0x25` | acknowledges, sets a flag of its own |
| `0x14204` | with that flag set: write enable, then `0xC7` to the picture flash, which is chip erase, then polls the flash's status until it is no longer busy |

The erase takes the five slots and the animation together. There is no
erase of one slot. The chip reads nothing from the keyboard until the
erase ends.

Dynatab75X: one flag, bit `0x80` at `+4`, set by both handlers.

The vendor's driver **[JS]**:

| | |
|---|---|
| report | `0xAC`, no payload, Bit7 |
| reply expected | `AC AA AA 55 55` |
| progress bar | 55 s, 100 steps of 550 ms |
| K8 (1055) | its class inherits this from the driver's common keyboard class. The K8's record does not set `isNoClearScreen` |

sharkfin sends `0xAC` to the RT100 and the K8 when the owner asks for the
display to be cleared: once, by cable, at the flash pace. It holds the
keyboard for 55 seconds after the answer, and as long when no answer
comes. Any other reply is reported and nothing is sent again. Every other
board is refused in the backend. Neither opcode may be sent blind.

The K8 has no firmware evidence of its own for this opcode. Its display
took stills and an animation built from the RT100's rules (issue #178).
**[HW]**

yc500-only in the vendor table, no gen2 entry: `0x20`/`0xA0` picture
index, `0x21`/`0xA1` picture data, `0x24`/`0xA4` animation data,
`0x26`/`0xA6` animation index, `0x2A` weather, `0x2B`/`0xAB` effect.
Both families: `0x22` display options, `0x27` display language, `0x28`
clock. `0x30`/`0x31` are display-chip boot in both families. See
Flashing.

### Clock [FW] [HW]

`0x28`, Bit7. The fields sit past the checksum. The vendor's app sends the
host's local time on every connect, both families, the same builder.

RT100 (`1379 v108_oledv104`, yc500): the dispatch table entry for `0x28`
is a handler of its own at `0x24498`, not the reject stub the unimplemented
display opcodes share. It reads bytes 8 to 14 and nothing else. Every field
below is a store into the clock structure at `0x221a0`.

Round-tripped on a K86 (2730), gen2: the panel's clock shows what was sent.

| byte | |
|---|---|
| 8, 9 | year, big-endian |
| 10 | month, 1..12 |
| 11 | day |
| 12 | hour, 0..23 |
| 13 | minute |
| 14 | second |

No read. The board answers nothing useful and keeps time itself from there.

## Flashing

A second HID dialect on a different product ID. sharkfin never sends any
of this. Host framing **[JS]** is from the vendor's base device class.
The dispatcher **[FW]** is from the 1724 bootloader (first 20 KB, load
`0x01000000`).

Boot entry and the USB image transfer have since been run end to end on a
K86 (1168): the board entered boot, took 3397 chunks and answered the
verify with `0x55`, and came back up on the new image. That was a user
recovering their own board with a tool built from this file, reported by
mail, not a round-trip on a bench here. The display-chip path below is
still unexercised, and so is RF.

### Enter boot [JS] [HW]

App mode, Bit7:

| | report |
|---|---|
| USB | `[0x7F, 0x55, 0xAA, 0x55, 0xAA]` |
| RF | `[0xF8, 0x55, 0xAA, 0x55, 0xAA, 0, 0, 0x82]` |
| display chip | `[0x30, 0x55, 0xAA, 0x55, 0xAA, 0, 0, 0]` |

USB re-enumerates as a boot PID. The vendor's boot table:

| vid:pid | |
|---|---|
| `3151:4036` | |
| `3151:502a` | |
| `3151:504d` | |
| `046a:012e` | |
| `046a:0130` | |
| `3151:4016` | K86 (1168), app PID `3151:4015` **[HW]** |

Which PID a given board lands on is not established beyond that table.
A second vendor table adds `3151:5024`.

`3151:4016` is not in either vendor table. It was read off a K86 that
entered boot and re-enumerated there. That board's app PID is
`3151:4015`, one below. Whether the boot PID is always the app PID plus
one is untested: no second board has been seen in boot mode. Over a
hundred yc500 boards share `3151:4015`, so a tool that assumes the
vendor tables are complete will not find them.

RF stays on the same USB path. Status opcode `0xF7`: the base class
treats boot as reply `[7]` and `[8]` both 1, and done as both 0.

### USB image transfer [JS] [FW] [HW]

Raw 64-byte reports, no Bit7. The host skips a prefix of the file and
sends the rest. The prefix is a host convention, not the 1724 write
address:

| class | skip |
|---|---|
| gen2 keyboard | 20480 |
| yc500 keyboard | 65536 |
| second vendor table (`3151:5024`) | 65536 |

| step | report |
|---|---|
| init | `[0xBA, 0xC0, cntLo, cntHi, len0, len1, len2]` |
| data | 64-byte chunks of the payload |
| verify | `[0xBA, 0xC2, cntLo, cntHi, s0, s1, s2, s3, len0, len1, len2, len3]` |

`cnt` is `ceil(len/64)`. `len` is the payload length, 24-bit. Checksum is
the plain byte-sum of the payload. The host sends four bytes; the
bootloader compares the low 24 bits.

Replies use opcode `0xAB`, second byte echoing `0xC0` or `0xC2`. Verify
sets byte 4 to `0x55` when the sum matches and on-chip read-back found no
errors, `0xAA` otherwise.

Dispatcher at `0x1000676`: `cmd = report[0] | report[1]<<8`. `0xC0BA`
calls init (`0x10005ac`). `0xC2BA` calls verify (`0x1000552`). Anything
else is ignored. Chunks are written on arrival at the flash-base
literal at `0x1000774` plus `index << 6` (`0x01010200` on the 1724
bootloader) with a 64-byte read-back compare. Only pass/fail and the
running error count leave over USB. There is no read command in boot
mode.

RF uses the same transfer from file offset 65536. **[JS]**

### Display chip and TFT [JS]

Stay in app mode. Bit7 on the command reports, no checksum on the data.

| | |
|---|---|
| OLED enter | `0x30`, as above |
| OLED poll | `0xB0` until it echoes and `reply[1] == 1` |
| OLED start | `0x31` plus the 16-bit chunk count |
| OLED data | 64-byte chunks from file offset 65536 |
| OLED verify | `0xB1` plus the byte-sum; success is `reply[1] == 0x55` |
| TFT probe | `0xB2` plus the page count; continue only if `reply[1] == 1` |
| TFT data | `0x32`, 56-byte pages |

### Hazards

| | |
|---|---|
| Sibling images | Same USB PID does not mean the same PCB. A wrong image that fails to run can leave the board unable to answer `0x7F`. No recovery without a running app or USB bootloader has been verified; SWD access and the ROM UART protocol are unverified. |
| Boot PID table | The vendor tables are incomplete. A K86 (1168) boots to `3151:4016`, which is in neither. A tool that only looks for the listed PIDs will report no board while one sits in the bootloader. |
| No USB dump | The dispatcher has no read. Flash contents never come out over USB. |
| Bootloader is kept | The host never sends the file prefix above. A board that can still enter boot can be written again. The 1724 write base is `0x01010200`, which is not either skip. |
| `0x30` | Display-chip boot, not USB boot. |

### Standalone updater resources

`tools/decode_upgrade.py` extracts the padded resources shipped with the
[TK75 US TMR 6.3 updater](https://cdn.shopify.com/s/files/1/0589/2508/8957/files/TK75_US_TMR_6.3.zip?v=1780562412).
It does not run the updater or communicate with hardware. The archive
labels this package ID3590, USB V404H, LCD V102, flash V100.

| Evidence | Value |
|---|---|
| Archive SHA-256 | `6155340582b2e85a1d2e960024c74c00a13aae5fae40c1f6843aa39f2a65a3b8` |
| `ry_upgrade.exe` SHA-256 | `bdc3f78e1ee55526339f07a8ad5a9c3161df1136030d1e702e44d534d0418bc0` |
| Resource selection | Function `0x0076A100`: x1 USB, x5 OLED, x7 flash |
| Resource decoding | Function `0x00769540`: retain first byte, remove next 202 bytes; retain last byte, remove preceding 202 bytes; inflate raw DEFLATE |
| Identity checks | `tool_config.json` sets `unlimited` and `unlimited_boot`, ID -1 and no version check |

| Resource | Decoded bytes | Decoded SHA-256 |
|---|---:|---|
| x1 | 136128 | `3d86ae77ff93b5c260e3601b02e92128a0e3c808b4316537908fd0e10ddb2b9f` |
| x5 | 349260 | `41a5aac48098e9a7ef14844c228bccfd4e86888ac256f3af47540771b66a918e` |
| x7 | 36812 | `18fcfbd699066e0a93a713d04a94d5ceb2cdebdbc0f3f242f51200afc5ae82f0` |

These are vendor payloads, not hardware readbacks. The package does not
establish a safe transition from ID4226 firmware to ID3590.

```sh
python3 tools/decode_upgrade.py /path/to/resources/x1 /tmp/tk75-keyboard.bin
python3 -m unittest discover -s tools -p 'test_decode_upgrade.py'
```

## Battery

No command on the keyboard's own collection. Over 2.4 GHz the receiver's
status reply carries it, byte 1. See Transport. **[HW]**

## Gotchas

- **A reply does not mean the hardware exists.** Firmware is shared across
  a lineage and answers for parts that are not fitted. Use the device
  record.
- **A read does not always reflect a write.** `GET_USERPIC` returns
  stale data; `GET_MACRO` does not.
- **An unsupported command returns the previous reply**, not an error.
  Compare against the preceding response, not against zero.
- **App mode and boot mode are different HID dialects.** `0xBA` belongs
  on a boot PID. `0x7F` belongs in app mode, and only with the trailer.
- **Shared opcode is not shared payload.** USERPIC and FN are the
  examples. Sending the yc500 header on gen2 is a live write.

## December 2026 board reports

### K75 and Shadow-X display evidence [FW]

| Board | Source | Announce | Pages |
|---|---|---|---|
| FEKER K75, 1195 | [Official K75 upgrade bundle](https://www.fekergaming.com/download/k75/), YC3121 V110 | `0x23B72` | `0x23C94` |
| EPOMAKER Shadow-X, 938 | OTA `938_v108_oledv107`, `firmwareFile.bin` | `0x229E4` | `0x22A94` |

Addresses are raw-image offsets. Both dispatch `0xA5` and `0x25`.
Shadow-X reads a u16 length; its 96×160 RGB565 frame fits.
K75 reads bytes 4, 5, 16 and 17 as a u32 and stores the result at
state offset 8. Its page handler uses a u16 page index, 56-byte pages,
and ten rotating 4 KiB buffers. The 240×240 frame is 115200 bytes.
The larger upload limit applies only to device 1195, not its siblings.
Both take still pictures only.

The owner keymaps match their firmware at `0x368C0` (K75) and
`0x35158` (Shadow-X). The K75 knob press is consumer usage `0xCD`,
Play/Pause. The Shadow-X selector has no keymap slots; the generic
picture's volume controls and Page Up are omitted.

`tools/decode_upgrade.py --embedded` extracts the K75 updaters without
running them. Each PE32 file has three identical ARM payloads. Their
pointer and length come from the updater's copy calls.

| Payload | Bytes | First PE file offset | SHA-256 |
|---|---:|---|---|
| Keyboard V110 | 282912 | `0xF76B22` | `223ef7a912785b6ac5e3562852b368149e0bbdf2d780aa8cf1a42ea6db51e3ac` |
| Display V109 | 341972 | `0xF76B22` | `315e3476c361d8c74c27b8379426b691312b1fbfac72f580bba2d6897e904ba2` |

### TK75 ID4226 attachment [FW]

[Issue #141's ID4226 package](https://github.com/user-attachments/files/35997441/ID4226_RY5088_JK_TK75-V6-US-A_V400H_LCD_V100_FLASH_V100_UP_2.zip)
has archive SHA-256
`580d858b371493813d9987a5cfbe0b6282e06ab2d8b08e500c42b862294e0634`.
The same padded-resource decoder extracts all three payloads.

| Resource | Bytes | SHA-256 |
|---|---:|---|
| x1 keyboard | 136172 | `8a6368eaced57d727006634fc3e72e4d678dddf795d3743da1fe2adea54b4bf7` |
| x5 display | 349268 | `b33917f6917fa03a13e64006cce12d39b958a73b3bd3287528f665f9aec2cc56` |
| x7 flash | 36812 | `18fcfbd699066e0a93a713d04a94d5ceb2cdebdbc0f3f242f51200afc5ae82f0` |

The dated readme (2026-08-12) says ID4226 branches from ID3590 V404H,
replaces automatic OS detection with holding Fn+A for three seconds,
and defaults to Windows. It does not describe V404 without H or V405.
The flash payload is byte-identical to the public ID3590 package.
The keyboard and display payloads differ.

In the ID4226 display image, glyph renderer `0x12394` adds a store of
1 to RAM `0x2A183` at `0x1242E..0x12432`, after updating the pixel buffer.
That store is absent from the public ID3590 image's corresponding routine.
This is a rendering change, not evidence that the reported green pixels
are fixed on hardware. The attachment does not establish safe cross-ID
flashing. OTA returned no record for ID4226 on 2026-12-07.
