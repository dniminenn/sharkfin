Beta. Back up from the Device tab before you rely on it.

## What changed in 0.14.1

- Add Akko MU02 device 1991 from issue #185, with its key picture, four profiles, debounce and sleep settings. It connected as a board sharkfin had no entry for.
- The Keydous AJ100 (device 4142) has its picture back. 0.14.0 showed it as a plain grid.

## What changed in 0.14.0

- sharkfin runs from a shell. `sharkfin info`, `sharkfin lighting --effect wave --color ff8800`, `sharkfin profile 2`, `sharkfin export board.json` and `sharkfin import board.json` do what the window does, and `sharkfin call` runs any other operation: keys, macros, paint, displays, switches. On Windows the program is `sharkfin-cli.exe`, in the folder the app was installed to.
- `sharkfin serve` stays open and takes one request per line, for a program that wants to drive a keyboard. `docs/API.md` lists every operation. The window, the browser build and the shell use the same ones, with the same rules and the same pauses between changes.
- One sharkfin program talks to a keyboard at a time. A second one says the keyboard is in use.
- A restore writes only the keys and settings that differ from the file, with settings a second apart. A restore could leave a keyboard unresponsive until it was unplugged.
- On boards that write a key to the profile they are on, a restore changes that profile only and names the other profiles that differ from the file. Switch to each and restore again. Before, keys meant for other profiles could land in the active one.
- A key change for a profile the keyboard is not on is refused on those boards.
- Clear the display of the Darmoshark K8 and the Epomaker RT100 from the Device page (issue #178). It erases every picture and the animation, and takes about a minute. The display cannot erase one picture alone.
- Setup no longer takes a keyboard without magnetic switches for one that has them. On some boards a wrong yes changed how profiles were addressed, and key changes stopped taking (issue #179). A yes stored by an earlier version is dropped on those boards. Run Setup again if the board does have magnetic switches.
- Setup's switch check counts only the slots that hold a key, so a 68-key magnetic board passes it (issue #184).
- Add Miller GM081 device 495 from issue #179, with its key picture and four profiles.
- Add CAROTMAS Mars68 PRO Wireless device 2431 from issue #184, with its key picture, four profiles and rainbow lighting. Setup's switch check unlocks switch settings.
- Add seven boards from the latest vendor catalogues, bringing the registry to 1541 boards: YUNZII C100, B75 PRO ISO-ES and C21, XinMeng Beat75, Oniverse Maegnus, OUSAID CN61T-US and Epomaker HE75V2 RU.
- Eight boards that were listed read-only accept changes: Keydous NJ68 PRO and NJ98-V2, OG87, CNC60, SG9077, VGN Neon75 Turbo, Hawkgaming HK560 and TIGO Muninn.

## What changed in 0.13.8

- The Macros page has an "all delays" field that sets every delay in a macro at once, including to 0 (issue #160).
- The AppImage no longer opens a gray window on systems with a recent Mesa graphics driver (issue #164). It uses the system's Wayland libraries when the system has them.
- The AppImage no longer prints two GIO module errors at launch on newer systems such as Debian 13 (issue #2).
- GamaKay LK67 device 149 (issue #134) and PIIFOX Swift68 Knob device 4037: Rainbow is sent the way these boards read it, and brightness runs 0 to 6. The LK67 shows its own list of effects.

## What changed in 0.13.7

- Send animated GIFs to the display of the Darmoshark K8 and the Epomaker RT100 (issue #161). The animation is kept beside the five picture slots: up to 194 frames on the K8 and 141 on the RT100.
- Add Akko 5087S device 2946 from issue #177, with its key picture, four profiles, whole-layer remapping and the rainbow setting its owner found.
- Add Epomaker EP64 device 1173 from issue #168, with its key picture. It was reported through its 2.4G receiver, so Setup is still required before changes.
- Add KeyCool K20 device 2615 from issue #173. It accepts changes without Setup, and the K20 PRO key picture is drawn once it has been matched against the board.
- Draw the MonsGeek M1 V5 TMR (devices 2247 and 4212, issues #176 and #174) and the Keydous NJ81-MAX CP (device 4207, issue #169) with their own key pictures from the start.

## What changed in 0.13.6

- Add Akko 3068B Plus device 447 from issue #163, with its key picture, four profiles, whole-layer remapping and rainbow lighting.
- Add AJAZZ ALUX68 MAX device 2403 from issue #166, with the ALUX68 PLUS key picture. Setup's switch check unlocks switch settings.

## What changed in 0.13.5

- Add Veekos Shine60 device 2744 from issue #158, with its key picture, four profiles, edge lighting and switch settings.
- The Rongyuan 940v3 (device 166) accepts changes without Setup and draws with its own key picture.
- The Darmoshark K8 accepts changes without Setup, and its 128 × 128 display takes pictures in all five slots.
- Paint switches the keyboard to the pattern it writes. Boards that store several patterns got the first one written while they could be showing another.

## What changed in 0.13.4

- Add RoyalAxe Y98 device 909, its owner-confirmed key picture and four profiles.
- Clear on the Macros page now erases the macro stored on the keyboard. It only emptied the list on screen, so the macro came back.

## What changed in 0.13.3

- Add FEKER IK75 PRO device 333, including its tested whole-layer remapping and edge lighting.
- Add FEKER K75 device 1195, its key picture and 240 × 240 display image uploads. Its firmware supports the larger frames this display needs.
- Add EPOMAKER Shadow-X device 938, its confirmed keymap and 96 × 160 display image uploads.
- Stop showing saved Custom actuation values while Comfort, Sensitive or Gaming is selected on older magnetic boards, including the Attack Shark K85.
- Extract embedded firmware from the K75 vendor updaters and document the separate TK75 ID4226 package supplied in issue #141.

## What changed in 0.13.2

- Remember the last switch settings sent from this app on older magnetic keyboards that cannot read them back. Settings changed elsewhere are not reflected in this history.
- Correct magnetic switch support and initial values for the Akko MOD007PC-CX, using its firmware.
- Add the confirmed Siukie PL108W picture and recognise the reported Attack Shark K75 RGB and 940v3 revisions. The latter two still need Setup to confirm their pictures and allow changes.
- Add nine boards from the latest vendor catalogues, bringing the registry to 1523 boards.
- Record the Darmoshark K8's 128 × 128 display and five image slots. Its driver supplies the packet format; image uploads remain blocked pending firmware or hardware verification.
- Wait 100 ms after a display accepts an image transfer before sending its first page.
- Add an offline tool to extract the keyboard, display and flash payloads from the TK75 TMR vendor update package.

## What changed in 0.13.1

- Add the Akko 5108B Plus Nordic picture, including ISO keys, calculator, mute and volume. The owner's new report confirms that 0.13.0 fixed its connection. Setup is still required before changes.
- Add the RT100 Wired revision from issue #138, with its confirmed picture and tested key remapping.
- Recognise the Darmoshark K8 and use its confirmed picture. Setup is still required before changes.
- Keep a known display visible when its version cannot be read, and clear the previous board's display version when changing keyboards. K8 and RT100 Wired image uploads remain unavailable because their display dimensions are not recorded.

## What changed in 0.13.0

- Check the USB connection used by the Akko 5108B Plus ISO in issue #137. Its response still needs confirmation on the keyboard.
- Let devices that do not answer collect a diagnostic bundle and report the connection error.
- Add the GamaKay LK67 and confirmed pictures for it, the 1stPlayer Monet T98 and Akko 5087 V5 HE TMR. The LK67 lighting problem remains unresolved.

## What changed in 0.12.1

- Run the Lighting preview at the keyboard's own speed on most Akko, MonsGeek, Epomaker and Attack Shark boards. (`3bc036a`)

## What changed in 0.12.0

- Add 88 boards from the vendors' latest catalogues and 7 from reports, 1507 in all. (`5a148ed`)
- Let 76 Akko and MonsGeek boards accept changes without asking first, by the command set Akko's own driver names. (`37561ab`)
- Add FEKER IK75 PRO, OUSAID DK67 V2, Siukie PL87W, Nyfter HE 82K, CoolKiller CK75, Akko MOD003 and MonsGeek FUN60 PRO UK. (`07a9e01`, `60092b4`, `5dc2afa`, `8b566b1`, `3b92289`, `2def304`, `544d5391`)
- Support the Keydous NJ87, and read its backlight colour the way its firmware stores it. (`7fcd72a`)
- Turn on wireless sleep settings for the Akko 5075B Plus. (`a44439f`)
- Let Setup carry on when a lighting restore does not read back but looks right to you. (`c29f0ea`)
- Offer the pictures again after Start over in Setup. (`c6b8fd3`)
- Remove the unused raw command, which could send any opcode. (`210b03f`)
- Restrict the desktop app to its own files with a content security policy. (`fafebb7`)
- Attest every release file and list its checksum, so a download can be verified. (`553b049`)

## What changed in 0.11.1

- Show the effective Command and Option assignments on K86 and VGN A75 in Mac mode, and use them during Setup key checks.
- Add the ALUX68 PLUS layout for device 2303, with Home above Delete.
- Reject the ADX MK0620 probe echo instead of reporting a false device ID.

## What changed in 0.11.0

- Add the confirmed Attack Shark X98HE layout. (`dbb63f7`)
- Enable Akko 5075B Plus configuration and edge lighting, with corrected colour selection. (`aea1c0f`)
- Prevent Setup from restoring lighting presets whose original colour setting cannot be preserved. (`68afa89`)

## What changed in 0.10.1

- Add recognition or confirmed pictures for Akko Air01, Gamakay TK75-PRO, VGN A75, ALUX68 PLUS, Keydous NJ80 AP500, SIKAKEYB SK5 wired and Cherry MX8.2 TMR DE. Ambiguous keys remain unassigned. (`55fb371`)
- Correct the Akko Air01 rainbow setting. (`55fb371`)
- Keep the original lighting and stop further Setup tests when restoration does not read back; checking again only reads the keyboard. (`55fb371`)

## What changed in 0.10.0

**Eighteen boards from the vendor's latest catalogue**, among them the
Epomaker HE68 Lite, Attack Shark X82HE and X65Ultra, HOWL 75 V2, YUNZII
C21 and Aurora 80. 1409 boards in all.

**Two more boards from reports.** Epomaker TH80 and the UK RT100 Wired,
from issues #79, #83, #77 and #78. Both draw out of the box.

**The Cherry MX8.2 TMR DE is writable without asking first.** Its own
answers settled which command set it speaks. Issue #82.

**Live travel no longer blanks the Switches tab.** The page crashed on the
first key press with live travel on. Seen on the Akko TAC75 HE and the
Cherry MX8.2 in issues #81 and #82.

## What changed in 0.9.7

**Two more boards.** Akko MOD68 HE and Siukie ACH105W, from reports in
issues #76 and #74. Both draw out of the box, and the MOD68 gets the
Switches tab.

**Setup no longer refuses a magnetic board at its factory settings.** Its
check wanted the keys' actuation points to differ, and a board nobody has
tuned reads the same value on every key, so every such board failed the
check and lost the Switches tab. Seen on the Akko MOD68 in issue #76.

## What changed in 0.9.6

**Three more boards.** Luminkey60 Pro, Akko MU01 UK and the German Akko
5098B, from reports in issues #68, #69 and #71. The first two draw out of
the box.

**The live travel view no longer reads a quiet key as released.** 0.9.5
did, and that was wrong: a key held still sends nothing, so it showed as
up. A slot keeps its last count until the board reports it again. Set
straight by the TK75HE-V2 owner in issue #67.

**The Linux AppImage stops printing gvfs errors on launch.** The image
carries its own glib and was loading the host's modules into it. Seen on
Debian 13 in issue #2.

## What changed in 0.9.5

**Keys no longer stick in the live travel view.** A board streaming travel
keeps one report at a time, so with several keys down a release can go
unreported and the key stayed pressed in the picture. A key that has gone
quiet now reads as up. Seen on a GamaKay TK75HE-V2 in issue #67.

**The live buttons on the Switches tab show what they will write.** A board
can bottom out deeper than the deepest actuation it accepts; the button
now says so and shows the value it sets.

## What changed in 0.9.4

**Live travel.** On a board with magnetic switches, plugged in by cable,
the Switches tab can show how far each key is pressed as you press it, in
millimetres. With a key picked, it keeps the deepest point you reached and
the largest lift that did not let go, and sets the actuation point or the
rapid trigger release step from them with one click. Press every key to
the bottom and it says which ones read short. Drawing a board that has no
picture, a key pressed on it names its slot, so the drawn key takes the
right label. Worked out from the board's own firmware and a GamaKay
TK75HE-V2 owner's capture in issue #67.

**Travel values read right on boards with firmware 5.00 and later.** Those
boards count travel in half-hundredths of a millimetre; sharkfin took every
board as hundredths, so the Switches tab showed double the real travel and
wrote half of what was set. The scale now follows the board's firmware
version, as the vendor's software does.

## What changed in 0.9.3

**The Linux AppImage can be updated in place** from this release on.
AppImageUpdate fetches the next one. The 0.9.2 file has no update
instructions, so that copy is downloaded once.

**The AppImage catalog page shows the Keys page** on an Attack Shark X86.

**macOS asks for Input Monitoring again.**

## What changed in 0.9.2

**Linux downloads start on Ubuntu 22.04 and Debian 12.** The 0.9.1
packages needed a C library from 2024, so those systems refused to open
them.

**Atas A75 and the Kwumsy K3 are in the registry**, from owners' reports.
The pictures matched on the boards.

## What changed in 0.9.1

**Pictures go to the slot you choose.** Boards whose display holds more
than one picture, five on the Gamakay TK75 TMR, used to get every upload
in the first slot while the display could be showing another. The Device
tab now asks which slot, says which one it wrote, and the data bundle
records whether the display accepted the picture.

**Akko 3098B is in the registry**, from an owner's report with the picture
built in. Its settings live on the keyboard interface, which on macOS needs
Input Monitoring permission: the app now asks for it and can open the
settings pane. Contributed by Shiroki Satsuki.

## What changed in 0.9.0

**Pick which switch is fitted.** Some boards take more than one switch
model, and a few take mechanical switches in the same sockets as magnetic
ones. The board has to be told what is in each socket, or the key does not
read right. The Switches tab now offers the models a board takes, per key
or for every key at once, on the 446 boards that list any. The Gamakay
TK75 TMR from issue #63 is one, with mechanical among its choices.

## What changed in 0.8.6

**The firmware version reads right on newer boards.** Many boards answered
the old version request with zeros and showed as 0.00. The app now reads
the version where those boards keep it.

**The data bundle asks one more question.** The read sweep now includes the
second version request the vendor's software sends on connect, so a report
says a little more about boards with a display.

**Akko 5075B Plus-S in Mac mode connects.** In Mac mode the board keeps its
settings on the keyboard's own interface. The app and the browser build now
look there for it. Its picture has the bottom row in the right order.

## What changed in 0.8.5

**A key change that the keyboard drops is retried the long way.** Some
firmware ignores the command that changes one key. The app now reads the
key back after writing it and, if the change did not land, rewrites the
whole keymap instead, the way the vendor's software does. It says so once,
and Setup's report notes it. Each change then takes a few seconds.

**Keyboards in Mac mode are found.** A board switched to Mac mode presents
itself as an Apple device. That id is now on the list the app and the
Linux permission rule match, so the board shows up either way.

**Akko 5075B Plus-S is in the registry** from an owner's report, with its
picture, four profiles and edge light.

## What changed in 0.8.4

**Remapping works on the Akko PC75B Plus+.** Its firmware ignores the
command sharkfin used to change one key, so a remap was accepted and then
dropped. The app now rewrites the whole keymap on this board, the way the
vendor's own software does. Its siblings on the same firmware are marked
to do the same once Setup has confirmed their command set.

**Akko PC75B Plus+ is in the registry** with its picture, four profiles,
debounce, sleep timers and edge light, from an owner's report.

## What changed in 0.8.3

**A data bundle says when it was cut short.** If the keyboard stopped
answering partway through collecting one, the app handed back a file that
simply ended, with nothing in it to show it was incomplete. It now stops
and says the board needs replugging.

**The Contribute tab explains an empty list.** A keyboard can be plugged
in and typing and still not appear there, because sharkfin only sees a
board that exposes a settings interface it speaks. The page says so now
instead of showing nothing.

**Refusing an oversized picture says why.** A frame too large for the
board's firmware to count now reports its size and the limit, rather than
saying only that it was too big.

## What changed in 0.8.2

**66 more keyboards.** The registry holds 1382 boards, 1143 of them
writable without setup. New names include the Hator HE180 and HE165,
Keydous NJ98EP in five European layouts, QwertyKeys NEO98 HEW, Epomaker
Glyph, KiiBoom MMD FIT68 and Cybrix30, cherry MX8.2 TMR DE, WOMIER
WD75-HE, DAGK K68, and the URX(R) Core 68HE Pro and 75HE. Several boards
moved to the brand that sells them, so a keyboard may be listed under a
different name than before.

**Finding your board no longer downloads every picture.** Matching used to
fetch the whole collection to score it. It now scores against a digest of
the pictures and fetches only the ones worth offering. This is most
noticeable in the browser on a slow connection.

**The Switches tab no longer throws away what you are editing.** The app
looks for the keyboard every few seconds, and the Switches and Device tabs
read the board again each time it did, closing any open dialog and
discarding changes that had not been sent. They now read again only when
the board itself changes. Reported and diagnosed in issue #52.

**The display clock can be set from the Device tab.** On a board with a
screen, Set clock writes this computer's time. Cable only.

## What changed in 0.8.1

**ANSI boards no longer get an ISO picture.** The firmware on many boards
maps the two ISO-only keys whether or not they are fitted, and an Attack
Shark K86 from issue #51 maps both plus the US backslash on an ANSI shell.
sharkfin took the pair as proof of ISO and drew a key beside left Shift
that was not there. The ISO picture is now offered only after you say no
to the plain one, and Setup has a "My keyboard has no such key" button
for the two keys it adds.

## What changed in 0.8.0

**Setup.** A keyboard sharkfin does not know can now be set up by its
owner. Setup shows the picture and asks if it is yours, allows changes,
has you press a few keys, turns the backlight red and asks what you see,
switches profile and back, remaps one key you choose, and on a board with
magnetic switches sets one key to a light touch and asks how it feels.
Every write is read back and put back. What you answer is kept for that
keyboard, so it works on your computer from then on, and it rides along
with the data bundle so it can work for everyone with the same board.
Setup runs over the cable only. A board that already works does not need
it; the Contribute tab has a "Run setup" button all the same.

**Switch settings on boards whose firmware has not been read** can be
opened by Setup's felt test, for that keyboard only: the write has to
read back and you have to feel it.

**Screen Colour read back as red.** A board sitting in that mode showed
red on the Lighting tab whatever colour it had; it keeps its own colour
now.

## What changed in 0.7.11

**The rainbow toggle is right on 106 more boards.** The vendor's driver
carries, for each board, which way its firmware reads the colour flag. Where
a board's firmware is not published, sharkfin now takes the answer from
there instead of assuming. The MonsGeek FUN60 PRO from issue #49 is one of
them: picking a colour gave a rainbow and asking for the rainbow gave one
colour.

**The "Swap them" link shows whenever a colour is in play,** in either
direction, and the data bundle prints which way the board is read and by
what evidence.

## What changed in 0.7.10

**162 more boards.** Akko, MonsGeek and Hator ship the same driver under
their own names with their own board tables, and those tables carry boards
the shared catalogue does not: 97 Akko, 36 MonsGeek and 29 Hator, the Hator
SKYFALL 80 PRO from issue #48 among them. The registry is 1316 boards. Akko's
report vendor id 38ee, so on Linux the udev rule below needs installing
again. 144 of the boards with a display can take a picture, 18 more than
before.

**The Display section says why there is no upload** on a board whose
display size is not on file, instead of showing three rows and nothing else.

## What changed in 0.7.9

**The rainbow toggle was backward on some boards.** Turning it on gave one
solid colour and turning it off gave the rainbow. Which way round a board
reads it now comes from the board's own firmware, which settles 33 of them,
mostly Akko and MonsGeek, plus the AttackShark X65HE and the Keydous
AJ68-CP. On any other board the Lighting page offers to swap the two and
remembers the answer for that board. The edge light follows it.

**The window no longer dies on Wayland with an Nvidia card.** It opened
blank and the app was gone in under a second. The drawing path behind that
is switched off on those two together, and left alone everywhere else.

## What changed in 0.7.8

**The Lighting page shows the effect.** An animation of the board's LEDs
runs above the effect chips and follows every chip, colour and slider.
It is timed from the keyboard's own firmware, mode by mode, so Flow, Layers,
Sine wave and the rest run at the board's pace. Layers and Sine wave play
the firmware's own scripts. The shapes of the other effects are drawn to
match by eye.

## What changed in 0.7.7

**VGN Neon75 Extreme** under its second device id (3391) is supported,
with the picture built in from the owner's keymap; the earlier revision
(3288) gets the same picture. Reported in issue #44.

**One bundle.** The Contribute tab's bundle now carries the keyboard
picture and your answer about it, so a board report is a single paste.
The Keys page's "send it in" opens the Contribute tab instead of copying a
second bundle. A board drawn from its built-in picture is no longer asked
for a report.

## What changed in 0.7.6

**The Keys page is the picture.** Click a key and the cap itself takes
your typing: type a name and Enter picks the match, or press the key you
want on another keyboard and it is assigned on the spot. The picker opens
on the key with search, recents and every group. The cap flashes when the
write lands.

**Pictures have controls.** A Picture menu on the Keys page edits the
current picture, tries another from the collection, or sends yours in. A
picture offered for confirmation can be fixed in the editor instead of
rejected. Drawings and picked pictures are remembered on boards that have a
built-in one too.

**One look across the app.** Sections replace cards on every page,
choices are chips, the one primary action on a screen is filled. The
editor's presets are drawn as small keyboards with their match counts.

## What changed in 0.7.5

**Draw your board.** When no stored picture matches your keyboard, the
Keys page lets you draw it instead of sending you to
keyboard-layout-editor.com. Start from a preset (60% to full size, ISO,
knob) or from the closest stored picture; each preset shows how many of
its keys your board has. As you draw, a key your board does not have dims,
and the keys it has that are not drawn yet are listed to add with one
click. The drawing goes through the same confirmation as any other
picture, and its bundle bakes it in for everyone with the board. Pasting a
keyboard-layout-editor drawing still works and opens in the editor.

## What changed in 0.7.4

**KOODO Solar** is supported (device id 1087), with its picture built in
from the owner's keymap. Reported in issue #42.

## What changed in 0.7.3

**Switch writes closed on 23 gen2 boards.** 0.7.1 let boards whose internal
name starts with `yc3121_` write their switch settings whatever their
command set. That prefix names the yc500 lineage whose firmware was read;
on gen2 (the JEDEL KL166 and 22 siblings) no image has been read, and the
KL166's firmware does not take the packets. Those boards are read-only
again until one is. Reported in issue #41.

## What changed in 0.7.2

**Lighting per board.** The Lighting page now offers the effects your
board's firmware has, from the vendor's own per-board table, instead of
one list for everyone. 26 boards (Akko's V5 HE lineage and siblings) get
Train and Endless and lose two wave directions they never had; the MK12
and MK14 get brightness 0 to 7. Most boards keep their 18.

**gen2 speed.** Boards on the gen2 command set ran every effect one step
slower than the vendor app at the same slider position and could not reach
their fastest. Read out of the X65HE image: the speed byte is a frame
divider that starts at 0 there, at 1 on yc500.

You can also use sharkfin without installing anything, at
[app.getsharkfin.com](https://app.getsharkfin.com/), in Chrome,
Edge or another Chromium browser. Same app, same keyboard.

Use a USB cable. Over the 2.4 GHz receiver sharkfin reads whatever the
receiver relays: some carry the settings channel, some carry nothing, and
the same model ships with both. Writes need the cable. Bluetooth has no
settings channel.

**Linux** needs a udev rule before either the app or the browser
can reach the keyboard. The .deb and .rpm install it; replug the
keyboard after installing. For the AppImage or the browser,
paste this and replug it:

```sh
echo 'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="3151|0461|046a|05ac|0984|0db0|145f|14a5|2ea8|3121|3299|331a|374a|379a|38a9|38ee|391d|3984|39a8|39ab|54ab", MODE="0660", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/70-sharkfin.rules >/dev/null \
  && sudo udevadm control --reload-rules && sudo udevadm trigger
```

To check a download: `gh attestation verify FILE --repo dniminenn/sharkfin`.
SHA256SUMS lists every file.

Not sure if your board is supported? See
[docs/BOARDS.md](https://github.com/dniminenn/sharkfin/blob/master/docs/BOARDS.md)
or [getsharkfin.com/boards](https://getsharkfin.com/boards/).
