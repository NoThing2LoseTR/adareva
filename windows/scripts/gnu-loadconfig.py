#!/usr/bin/env python3

import struct
import sys

SIZE = 112
PATTERN = struct.pack("<I", SIZE) + bytes(74) + struct.pack("<H", 0x800) + bytes(32)
LOAD_CONFIG = 10

def checksum(data: bytes, at: int) -> int:
    length = len(data)
    data = data[:at] + bytes(4) + data[at + 4 :]
    if length % 2:
        data += b"\0"
    total = 0
    for (word,) in struct.iter_unpack("<H", data):
        total += word
        total = (total & 0xFFFF) + (total >> 16)
    total = (total & 0xFFFF) + (total >> 16)
    return (total + length) & 0xFFFFFFFF

def places(data: bytes, pattern: bytes) -> list:
    found, start = [], 0
    while (i := data.find(pattern, start)) >= 0:
        found.append(i)
        start = i + 1
    return found

def main(path: str) -> None:
    data = bytearray(open(path, "rb").read())
    found = places(bytes(data), PATTERN)
    if len(found) != 1:
        sys.exit(f"{path}: the load configuration was found {len(found)} times, not once")
    at = found[0]
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        sys.exit(f"{path}: not a PE file")
    sections, optional_size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    if struct.unpack_from("<H", data, opt)[0] != 0x20B:
        sys.exit(f"{path}: not a 64-bit program")
    rva = None
    for n in range(sections):
        s = opt + optional_size + n * 40
        virtual_address, raw_size, raw_at = struct.unpack_from("<III", data, s + 12)
        if raw_at <= at < raw_at + raw_size:
            rva = at - raw_at + virtual_address
    if rva is None:
        sys.exit(f"{path}: the load configuration is in no section")
    entry = opt + 112 + LOAD_CONFIG * 8
    struct.pack_into("<II", data, entry, rva, SIZE)
    sum_at = opt + 64
    struct.pack_into("<I", data, sum_at, checksum(bytes(data), sum_at))
    open(path, "wb").write(data)
    print(f"{path}: load configuration at {rva:#x}")

if __name__ == "__main__":
    main(sys.argv[1])
