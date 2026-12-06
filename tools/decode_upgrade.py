#!/usr/bin/env python3
# SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
# SPDX-License-Identifier: GPL-3.0-or-later
"""Extract a ROYUAN updater resource without running the updater or using USB.

ry_upgrade.exe (TK75 US TMR 6.3), function 0x00769540, removes two
202-byte padding blocks, then inflates the remaining raw DEFLATE stream.
This extracts bytes only. It does not establish hardware compatibility.
"""

import argparse
import hashlib
from pathlib import Path
import zlib

MAX_OUTPUT = 64 * 1024 * 1024


def decode(data: bytes, limit: int = MAX_OUTPUT) -> bytes:
    if len(data) < 406:
        raise ValueError("resource is empty or shorter than the padded stream")
    compressed = data[:1] + data[203:-203] + data[-1:]
    inflater = zlib.decompressobj(-15)
    try:
        result = inflater.decompress(compressed, limit + 1)
    except zlib.error as exc:
        raise ValueError(f"invalid DEFLATE stream: {exc}") from exc
    if len(result) > limit or inflater.unconsumed_tail:
        raise ValueError("decoded resource exceeds the output limit")
    if not inflater.eof or inflater.unused_data:
        raise ValueError("incomplete stream or trailing compressed data")
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("resource", type=Path, help="resources/x1, x5 or x7")
    parser.add_argument("output", type=Path, help="new output file; never overwritten")
    args = parser.parse_args()
    try:
        result = decode(args.resource.read_bytes())
        with args.output.open("xb") as out:
            out.write(result)
    except (OSError, ValueError) as exc:
        parser.exit(1, f"{exc}\n")
    print(f"{len(result)} bytes, SHA-256 {hashlib.sha256(result).hexdigest()}")


if __name__ == "__main__":
    main()
