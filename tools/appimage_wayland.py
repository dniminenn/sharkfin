#!/usr/bin/env python3
# SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
# SPDX-License-Identifier: GPL-3.0-or-later
"""Make an unpacked AppImage use the host's Wayland libraries.

The image takes Mesa from the host, and Mesa links the host's
libwayland-client. The copy in the image is the build machine's. It loads
first, a newer Mesa fails its symbol lookup against it, and the window stays
gray with "Could not create default EGL display" (issue #164).

The image's copies move to usr/lib/fallback/<name>/ and a launch hook puts
them back on the path only when the host has none.

    appimage_wayland.py APPDIR          apply
    appimage_wayland.py --check APPDIR  fail unless applied
"""

import sys
from pathlib import Path

LIBS = ("libwayland-client.so.0", "libwayland-server.so.0")
HOOK = "sharkfin-wayland.sh"
ANCHOR = 'source "$this_dir"/apprun-hooks/"linuxdeploy-plugin-gtk.sh"\n'
SOURCE = f'source "$this_dir"/apprun-hooks/"{HOOK}"\n'

SCRIPT = """\
# Written by tools/appimage_wayland.py.
for sharkfin_lib in @LIBS@; do
    if { ldconfig -p 2>/dev/null || /sbin/ldconfig -p 2>/dev/null; } \\
        | grep -q "$sharkfin_lib .*x86-64"; then
        continue
    fi
    sharkfin_found=
    for sharkfin_dir in /usr/lib/x86_64-linux-gnu /usr/lib64 /usr/lib /lib/x86_64-linux-gnu /lib64; do
        if [ -e "$sharkfin_dir/$sharkfin_lib" ]; then
            sharkfin_found=1
            break
        fi
    done
    if [ -z "$sharkfin_found" ]; then
        export LD_LIBRARY_PATH="$APPDIR/usr/lib/fallback/$sharkfin_lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    fi
done
unset sharkfin_lib sharkfin_dir sharkfin_found
""".replace("@LIBS@", " ".join(LIBS))


def apply(root: Path) -> None:
    lib = root / "usr/lib"
    for name in LIBS:
        src = lib / name
        if not src.is_file():
            sys.exit(f"{src} is missing")
        dst = lib / "fallback" / name
        dst.mkdir(parents=True)
        src.rename(dst / name)
    (root / "apprun-hooks" / HOOK).write_text(SCRIPT)
    apprun = root / "AppRun"
    text = apprun.read_text()
    if text.count(ANCHOR) != 1:
        sys.exit("AppRun does not source the GTK hook where expected")
    apprun.write_text(text.replace(ANCHOR, ANCHOR + SOURCE))


def check(root: Path) -> None:
    lib = root / "usr/lib"
    for name in LIBS:
        if (lib / name).exists():
            sys.exit(f"usr/lib/{name} is still in the image")
        if not (lib / "fallback" / name / name).is_file():
            sys.exit(f"usr/lib/fallback/{name}/{name} is missing")
    if (root / "apprun-hooks" / HOOK).read_text() != SCRIPT:
        sys.exit(f"apprun-hooks/{HOOK} differs")
    if (root / "AppRun").read_text().count(SOURCE) != 1:
        sys.exit(f"AppRun does not source {HOOK}")


def main() -> None:
    args = sys.argv[1:]
    checking = args[:1] == ["--check"]
    if checking:
        args = args[1:]
    if len(args) != 1:
        sys.exit(__doc__)
    (check if checking else apply)(Path(args[0]))


if __name__ == "__main__":
    main()
