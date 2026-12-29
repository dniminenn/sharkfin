# Contributing

Reporting a bug or a board? You don't need any of this. Open the app's
**Contribute** tab, collect a bundle, and paste it into an
[issue](https://github.com/dniminenn/sharkfin/issues/new/choose).

Did the Keys page show a picture of your keyboard and ask whether it
looks right? Answering it is a contribution too. Say yes, and the bundle
from the Contribute tab carries the picture; paste it into a board report
and the picture ships built in, for you and everyone else with your
board. Say no and the next closest picture is shown. If none of them fit,
the Keys page lets you draw the board, starting from a preset or the
closest picture, and the bundle carries the drawing the same way.

## Development

```sh
cd app && npm install
npm run tauri dev      # the app
npm run web:build      # the browser build -> app/dist-web
cargo test --workspace --lib   # protocol tests, no hardware needed (app/src-tauri/)
```

macOS bundles are ad-hoc signed by default. An Input Monitoring grant is
keyed to the signature, so a rebuild needs a new grant; set
`APPLE_SIGNING_IDENTITY` to a certificate for a build that keeps it.

The browser build is the same frontend and the same core. `app/src-web`
links `sharkfin-core` and builds it as wasm, with WebHID as the transport,
and the page calls the same method table the desktop app does. The one
frontend file that differs is the bridge: `@/lib/bridge` is aliased to
`src/web/bridge.ts`, which holds what a page has in place of a desktop: the
device picker, its own input reports, downloads in place of files. It needs
`rustup target add wasm32-unknown-unknown` and
[wasm-pack](https://drager.github.io/wasm-pack/).

With a keyboard plugged in, `app/src-tauri/examples/` has a few tools that
talk to it directly. `smoke` checks it answers at all, `probe` shows which
command family it speaks, `restore_light` fixes a backlight you've made
invisible, and the `*_roundtrip` ones write a value, read it back and put
the original back.

Before committing, make sure all of these pass. CI runs them on Linux,
Windows and macOS:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --lib
npx tsc --noEmit
npx tsc -p tsconfig.web.json --noEmit
(cd src-web && cargo fmt --check \
  && cargo clippy --target wasm32-unknown-unknown --all-targets -- -D warnings)
```

Style notes:

- Comments are terse: state constraints the code cannot, never narrate
  what the next line does.
- UI uses shadcn/ui components only. Colours come from the colorway CSS
  variables in `app/src/index.css`, never hard-coded; keycap styling is the
  `.keycap` class.
- Pacing and rate limits belong in the core, next to the packet builders, so
  both builds inherit them. The browser has no backend to put them behind.

## Boards the registry does not know

A board whose id is in no entry is not refused. `app/core/src/derive.rs`
reads the same probes the data bundle collects and settles the family the
way every hand-added board's was settled: yc500 answers its keymap on
`0x89` and a fixed all-0xFF table on `0x8A`, gen2 answers options on
`0x89` and its keymap on `0x8A`, and the sleep timers sit at different
bytes in each, which serves as a contradiction check. Anything that fits
both ways or neither stays unknown and read-only. The derived entry takes
its name from the USB product string, `Unknown` for the picture so the Keys
page matches one against the board, and its features off the sweep. The
app marks it `unregistered`, shows what it detected, and writes only after
the owner allows it for the session. The bundle still says "not in the
registry", so the report that adds a real entry is unchanged.

## Adding a read-only board

Four boards in the registry resolve to no known command family, so
sharkfin won't write to them. To add one you need the board in hand:
identify its family with `cargo run -p sharkfin-core --example probe` (read-only, sends
both families' GET commands), check the replies against
[`docs/PROTOCOL.md`](docs/PROTOCOL.md), then confirm writes with the
`*_roundtrip` examples. Adding the family to `KNOWN_FAMILIES` in
`app/core/src/registry.rs` is the only code change. Every
family-dependent opcode already routes through the tables in
`app/core/src/protocol/`.

## Where the code lives

| | |
|---|---|
| `app/core` | `sharkfin-core`: everything about a board, with no window in it |
| `app/cli` | `sharkfin-cli`: the commands, `call`, `methods` and `serve` |
| `app/src-tauri` | the window: one command, `call`, into the core's table |
| `app/src-web` | the browser build: the same core as wasm, over WebHID |
| `app/src` | the frontend both the window and the browser build show |

Every operation is one entry of the method table in `app/core/src/api.rs`:
a name, typed parameters, a result. The window, the browser build,
`sharkfin call` and `sharkfin serve` all go through it and through nothing
else, so the window can do nothing another program cannot. The command
line's named commands (`lighting`, `profile` and the rest) call the same
`board` functions directly: a check that has to hold for every caller goes
in the `board` function, not in the table's dispatch. [`docs/API.md`](docs/API.md) is the
reference; a test fails when a method is missing from it.

Inside the core:

| file | |
|---|---|
| `api.rs` | the method table, `dispatch`, and `call` for a desktop program |
| `board.rs` | every operation, once: the open board, the gates and the pacing, async, over any `Host` |
| `desktop.rs` | the desktop `Host`: discovery over hidapi, files, the lock, and `block_on` around each call |
| `lighting.rs` | what a board's lighting takes |
| `claim.rs` | one sharkfin program on a keyboard at a time |
| `protocol/` | packets and payloads, a file per area: opcodes, gen2, magnetic switches, receiver |
| `wire.rs` | `Node` is the four primitives a backend provides, `Wire` every exchange derived from them: relay, roundtrip, identify |
| `ops.rs` | the conversations a command has with a board |
| `session.rs` | what a connected board lets the owner do |
| `registry.rs`, `derive.rs` | which board this is, and what it supports |

A build brings a `Host` (`board.rs`): its transport, its clock, and the
few things only it has. The desktop's is `desktop.rs`. The browser's is
`app/src-web/src/lib.rs`, which is WebHID and nothing about boards.

A new operation is a function in `ops.rs`, a function in `board.rs`, a line
in the table and a line in `app/src/lib/backend.ts`. Both builds have it
from that. Nothing about a board is written twice.

An exchange holds a turn (`State::turn`) from its first report to its
last, so a poll never lands inside a flash batch. A function that already
holds one must not call another that takes one.

A write says how it is spaced (`Pace`), and `with_writable` settles that
with the turn in hand: a write that queued behind a long exchange is still
spaced from its end. A board is adopted (`State::adopt`) only while no call
is in flight, because a call works from the board that was open when it
began. `api::dispatch` counts them. A program that calls `board` functions
from several tasks holds `State::enter` around each, except `scan`. `scan`
adopts a board, and adoption waits for every call in flight to end: a guard
held around `scan` would wait for itself.

A command that runs once from a shell takes a turn at the keyboard and
keeps it until the quiet its write asked for is over; a program that stays
open, the window or `sharkfin serve`, holds the keyboard until it exits.
Two lock files in the user's runtime directory carry both (`claim.rs`).

## Regenerating vendor data

`tools/extract_vendor_data.py` regenerates the device registry
(`app/src-tauri/data/devices.json`) and the vendor layouts
(`app/src/lib/layouts/vendor/*.json`) from a vendor webapp release.

Prettify the vendor bundle first, then point the script at it:

```sh
npx -y prettier --parser babel <app>/dist/js/index.*.js > /tmp/bundle.pretty.js
python3 tools/extract_vendor_data.py /tmp/bundle.pretty.js --dist-js <app>/dist/js
```

`--dist-js` is repeatable. Every brand ships the same driver with only
its own devices' layouts bundled, so unioning several brands' builds is
how layout coverage grows:

```sh
python3 tools/extract_vendor_data.py /tmp/bundle.pretty.js \
    --dist-js attackshark/dist/js --dist-js noppoo/dist/js --dist-js ikbc/dist/js
```

The script:

- Parses the device registry arrays out of the prettified main bundle.
- Parses the device registry arrays out of the prettified main bundle.
- Classifies each device's protocol family from the lazy-loader
  dependency lists in the minified dist chunks. The base chunks are matched
  by content, not filename: yc500 declares `FEA_CMD_SET_KEYMATRIX = 9`,
  gen2 declares `10`. Hashes change between builds. (Family determines
  whether sharkfin will write to a board.)
- Merges `app/src-tauri/data/devices.extra.json`: boards the vendor has
  removed from its catalogue, boards it never listed, and corrections to
  boards it describes wrongly. A correction is marked `_override` and
  carries only the fields it replaces, usually `keyLayout`. Each entry
  records its own evidence in `_` keys, which are stripped on merge.
  `hand_added_boards_survive_a_regeneration` fails if a run drops one.
- Merges `app/src-tauri/data/devices.legacy.json` the same way. It is
  generated by `tools/legacy_table.py` from the vendor's older driver table
  (see the tool's docstring) for boards that left the current tables but
  still publish firmware: identity and USB ids from the table, the picture
  from the firmware keymap when exactly one shipped picture matches it,
  family `unknown` so the app settles it from the board at connect.
- Keeps any layout file marked `"local": true`. Those are hand-made from
  hardware evidence for boards no vendor layout fits, and regeneration
  neither deletes nor overwrites them. The name must not match a vendor
  layout, or it would replace that picture for every board pointing at it,
  and the run stops if it does. `local_layouts_stay_local` fails if the
  flag is ever dropped, which would leave the next run free to delete the
  file.
- Extracts every bundled `*_keymappings_ui_info` layout object, and the
  SVG scenes newer builds ship instead. A layout named for a revision
  (`_v2`) falls back to the base revision's drawing, which is what the
  vendor's own component does.
- Fills in slot indices from each board's factory keymap, best source
  first: the board's own firmware (`keymap-evidence.json`, below), a
  layout confirmed inside a sibling's firmware (`matrix-evidence.json`),
  then the vendor's `defaultMatrix` for yc500 boards alone. Omitted when
  nothing resolves.
- Splits a picture whose boards ship different factory keymaps into one
  copy per keymap, `Name~k1`, `Name~k2`, numbered by the lowest board id
  shipping each, and points every board at the copy carrying its own
  keymap. The shared name keeps the geometry alone, for boards whose
  keymap nobody has.

A build with no `defaultMatrix` yields geometry-only layouts. Copying
those over layouts that have `matrixIndex` loses it silently, so diff the
layout output before copying it in.

`app/src/lib/layouts/x86.json` is hand-maintained as the canonical layout for
`Common80_k72x86` and is never regenerated.

### Reading keymaps from firmware

Which physical key a write lands on comes from the board's factory
keymap, so that keymap needs better evidence than the vendor's
JavaScript. The vendor publishes firmware per board, and the keyboard
image carries the factory keymap as a table of 4-byte slot entries, the
same bytes `GET_KEYMATRIX` returns, with copies in the settings area.
Where both exist they agree on 79 boards of 84; on the other five the
firmware carries a few entries the JavaScript lacks, a knob or a spare
key, and the firmware's version is the one recorded.

```sh
python3 tools/firmware_keymaps.py
```

It downloads each board's package once (cached under
`~/vendor-builds/firmware/pkg`, with the channel's "nothing for this id"
answers cached beside them), finds the table in the image, and records
the board, firmware version, image member, offset, copy count, how the
table was located and the table itself in
`app/src-tauri/data/keymap-evidence.json`, which is committed, so
regenerating the registry downloads nothing. Pass the vendor builds with
`--dist-js`: where the JavaScript carries a keymap for the board, its
bytes locate the table in the image, which settles where slot 0 is. A
table found from its Escape entry alone is recorded only when the slot
before it is not empty, since a board whose first slot is empty would
otherwise be read one slot late. The channel answers a bare 400 to a
burst of requests, which the tool refuses to read as "no firmware"; wait
and rerun, the cache keeps what landed.

`tools/verify_matrix.py` is the older check: it confirms a layout's
vendor `defaultMatrix` byte for byte inside a board's firmware and
records it in `matrix-evidence.json`. It still counts as a source for
boards without their own record.

A board that publishes no firmware confirms nothing. And boards sharing a
picture do not always share a keymap. `Common68_ZAP68` is shared by 33
boards, and their own factory keymaps show 5 with a Right Ctrl and 26
without. `Common82_NBD_IK75` carries six distinct keymaps, differing by
whole columns. That is what the per-keymap variants above are for: each
board is drawn with its own keymap, and a board with none is matched at
runtime instead of drawn from a sibling's.

`tools/coverage.py` reports how many boards have a rendered layout and
which layouts the writable boards still need.

`tools/led_flags.py` reads the same packages for a different fact: which
LEDPARAM flags value a board paints as the rainbow. It is `8` on most
boards and `7` on 33 of the 133 whose firmware could be read, and a board
with it wrong shows one solid colour where its owner asked for the
rainbow. The verdicts go in `app/src-tauri/data/led-flags.json`, which is
committed and read at load. It needs `arm-none-eabi-objdump` on PATH.

```sh
python3 tools/led_flags.py
```

`tools/vendor_led_flags.py` reads the same fact out of the vendor
driver's device classes, one class per board, for the boards whose
firmware is not published. Its verdicts go in
`app/src-tauri/data/led-flags.vendor.json`; the firmware's win where both
exist, and they agree on every board but the X65HE.

```sh
python3 tools/vendor_led_flags.py ~/vendor-builds/gearhub-*/dist/js ~/vendor-builds/monsgeek-*/dist/js
```

Hardware-confirmed `ledFlagsSwapped: true` in `devices.extra.json` takes
precedence over both files. Boards without any evidence keep `8`.
Owners can say otherwise from the
Lighting page, which settles it for that board without a release, and
the data bundle prints which way the board is read and by what evidence.

### ISO boards

Almost every layout the vendor ships is ANSI, and ISO boards keep turning
up. The difference is mechanical: left Shift gives up a unit to
NonUsBackslash, Enter gives up one to NonUsHash. So when a board reports
both of those keys, `app/src/lib/iso.ts` derives the ISO version of
every candidate picture.

The keymap says only that the board could be ISO, not that it is. An ANSI
board shares a PCB with its ISO version, and the firmware maps the
unfitted positions anyway: most keymaps on record carry both usages, and
an Attack Shark K86 carries both plus the US backslash on an ANSI shell.
A Cypher 81 carries NonUsBackslash alone, so a board without both is
never derived. The derived picture explains two more entries than its
parent and would outscore it on every such board, so it is offered
behind the plain picture instead, and the owner reaches it by saying no
to that one. A board whose shipped picture already fits is not offered
the derivation at all; its owner asks for other pictures from the Keys
tab. In setup, a derived picture asks for its two added keys, and an
owner with no such key says so, which moves on to the next picture.

A derived picture names no file on disk, so its bundle carries the
geometry under `picture json:` and bakes like a pasted drawing, and a
confirmed one is rebuilt from its name rather than loaded.

### Baking a layout bundle

For a board without a usable layout, the app searches every stored
picture for the best match against the board's keymap and asks the owner
to confirm one; owners can also draw the board, or paste a
keyboard-layout-editor drawing.
The data bundle from the Contribute tab then carries a picture section:
the confirmed geometry's name (`picture :`, or the drawing itself under
`picture json:`), the owner's verdict, and the keymap it matched, which
is the `defaultMatrix` the vendor build was missing. To bake it in:

```sh
python3 tools/bake_layout.py bundle.txt
python3 tools/coverage.py --markdown
```

The file written is the bundle's `layout :` name, with geometry taken
from the confirmed picture when the two differ. When the registry says
`Unknown`, pass `--name` to choose the new file and point the board's
registry entry at it.

The tool refuses a bundle the owner did not confirm, a layout that
already has slot data, an Unknown target without `--name`, and any
ambiguous key pairing (twin keys, or a contributor whose board was
remapped); `--force` overrides after inspection. It prints every board
that shares the layout, since the bake reaches all of them.

### Third-party notices

`THIRD-PARTY-NOTICES.md` lists every component redistributed inside the
binaries, and ships with them. Regenerate it after adding, removing or
upgrading a dependency:

```sh
cd app && npx vite build --sourcemap
python3 tools/notices.py
```

The web package list comes from the sourcemaps of that build, so build-only
tools are never listed and nothing that ships is missed. CI runs
`tools/notices.py --check` and fails if the list has drifted.

### Releasing

Push a `v*` tag. The workflow drafts the release once, in a job the three
platform builds wait on, then each uploads into it. They used to create it
themselves, and in v0.2.7 two of them created one each: the published
release had the Linux binaries and the Windows and macOS ones sat on a
second draft nobody could see.

Per-release notes are `.github/release-notes.md`, so they show up in the
diff for review rather than sitting inline in the workflow. Edit the "What
changed" section before tagging.

### Vendor builds stay out of this repo

Keep vendor builds outside the working tree and point `--dist-js` at them
there. They are intentionally not gitignored. Commit only the generated
registry and layout JSON.
