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
import re
import struct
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


def decode_embedded(data: bytes) -> bytes:
    """Read the identical ARM payloads copied by the K75 PE32 updater.

    Each copy call pushes its byte count, then the payload's VA. Require
    three independent references with identical contents, not a guessed
    boundary between binary data and strings.
    """
    def u16(offset):
        return struct.unpack_from("<H", data, offset)[0]

    def u32(offset):
        return struct.unpack_from("<I", data, offset)[0]

    try:
        pe = u32(0x3C)
        if data[:2] != b"MZ" or data[pe:pe + 4] != b"PE\0\0" or u16(pe + 24) != 0x10B:
            raise ValueError("expected a PE32 updater")
        base = u32(pe + 52)
        table = pe + 24 + u16(pe + 20)
        sections = [struct.unpack_from("<8sIIII", data, table + 40 * i)
                    for i in range(u16(pe + 6))]
        copies = []
        for match in re.finditer(re.escape(bytes.fromhex("65480047002055e0")), data):
            start = match.start()
            section = next((s for s in sections if s[4] <= start < s[4] + s[3]), None)
            if section is None:
                continue
            address = base + section[2] + start - section[4]
            pattern = rb"\x68(.{4})\x68" + re.escape(struct.pack("<I", address)) + rb"\x50\xe8"
            refs = list(re.finditer(pattern, data, re.DOTALL))
            if len(refs) != 1:
                continue
            length = struct.unpack("<I", refs[0][1])[0]
            if not 65536 <= length <= MAX_OUTPUT or start + length > min(len(data), section[4] + section[3]):
                raise ValueError("embedded payload is outside its section")
            copies.append(data[start:start + length])
        if len(copies) != 3 or any(p != copies[0] for p in copies):
            raise ValueError("expected three identical referenced firmware payloads")
        return copies[0]
    except (struct.error, OverflowError) as exc:
        raise ValueError("truncated PE updater") from exc


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("resource", type=Path, help="resources/x1, x5 or x7")
    parser.add_argument("output", type=Path, help="new output file; never overwritten")
    parser.add_argument("--embedded", action="store_true", help="extract the K75 PE32 embedded payload")
    args = parser.parse_args()
    try:
        result = (decode_embedded if args.embedded else decode)(args.resource.read_bytes())
        with args.output.open("xb") as out:
            out.write(result)
    except (OSError, ValueError) as exc:
        parser.exit(1, f"{exc}\n")
    print(f"{len(result)} bytes, SHA-256 {hashlib.sha256(result).hexdigest()}")


if __name__ == "__main__":
    main()
