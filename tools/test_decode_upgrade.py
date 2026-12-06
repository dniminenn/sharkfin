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


if __name__ == "__main__":
    unittest.main()
