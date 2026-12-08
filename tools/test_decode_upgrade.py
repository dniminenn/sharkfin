# SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
# SPDX-License-Identifier: GPL-3.0-or-later
import unittest
import zlib

from decode_upgrade import decode


def resource(payload: bytes) -> bytes:
    compressor = zlib.compressobj(wbits=-15)
    stream = compressor.compress(payload) + compressor.flush()
    return stream[:1] + bytes(202) + stream[1:-1] + bytes(202) + stream[-1:]


class DecodeTests(unittest.TestCase):
    def test_extracts_binary_payload(self):
        payload = bytes(range(256)) * 512
        self.assertEqual(decode(resource(payload)), payload)

    def test_rejects_empty_and_corrupt_resources(self):
        for data in (b"", bytes(405), bytes(500), resource(b"firmware")[:-1]):
            with self.subTest(length=len(data)), self.assertRaises(ValueError):
                decode(data)

    def test_limits_inflated_size(self):
        with self.assertRaisesRegex(ValueError, "output limit"):
            decode(resource(bytes(4096)), limit=1024)


class EmbeddedTests(unittest.TestCase):
    @staticmethod
    def updater():
        import struct
        payload = bytes.fromhex("65480047002055e0") + bytes(65536 - 8)
        data = bytearray(0x400 + len(payload) * 3)
        data[:2] = b"MZ"
        struct.pack_into("<I", data, 0x3C, 0x80)
        data[0x80:0x84] = b"PE\0\0"
        struct.pack_into("<H", data, 0x86, 1)
        struct.pack_into("<H", data, 0x94, 0xE0)
        struct.pack_into("<H", data, 0x98, 0x10B)
        struct.pack_into("<I", data, 0xB4, 0x400000)
        struct.pack_into("<8sIIII", data, 0x178, b".rdata", len(data) - 0x400, 0x1000, len(data) - 0x400, 0x400)
        for i in range(3):
            start = 0x400 + i * len(payload)
            data[start:start + len(payload)] = payload
            call = b"\x68" + struct.pack("<I", len(payload)) + b"\x68" + struct.pack("<I", 0x401000 + i * len(payload)) + b"\x50\xe8"
            data[0x200 + i * 16:0x200 + i * 16 + len(call)] = call
        return data, payload

    def test_extracts_referenced_copies(self):
        from decode_upgrade import decode_embedded
        data, payload = self.updater()
        self.assertEqual(decode_embedded(data), payload)

    def test_rejects_disagreeing_or_truncated_copies(self):
        from decode_upgrade import decode_embedded
        data, _ = self.updater()
        data[-1] = 1
        for bad in (data, data[:64], data[:-100]):
            with self.assertRaises(ValueError):
                decode_embedded(bad)


if __name__ == "__main__":
    unittest.main()
