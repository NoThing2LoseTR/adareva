import base64
import hashlib
import struct
import sys
import zlib
from pathlib import Path

BLOCK = 64 * 1024
STORED = {'.png', '.jpg', '.jpeg', '.gif'}
VERSION = 45
DESCRIPTOR = 0x0008

CONTENT_TYPES = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\r\n'
                 '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                 '<Default Extension="png" ContentType="image/png"/>'
                 '<Default Extension="xml" ContentType="application/vnd.ms-appx.manifest+xml"/>'
                 '<Override PartName="/AppxBlockMap.xml" ContentType="application/vnd.ms-appx.blockmap+xml"/>'
                 '</Types>')

def dos_time(day: str, time=(14, 42, 20)):
    y, m, d = (int(x) for x in day.split('-'))
    h, mi, s = time
    return (h << 11) | (mi << 5) | (s // 2), ((y - 1980) << 9) | (m << 5) | d

def pieces(name: str, data: bytes):
    chunks = [data[i:i + BLOCK] for i in range(0, len(data), BLOCK)] or [b'']
    hashes = [base64.b64encode(hashlib.sha256(c).digest()).decode() for c in chunks]
    if Path(name).suffix.lower() in STORED:
        return 0, data, [(h, None) for h in hashes]
    c = zlib.compressobj(9, zlib.DEFLATED, -15)
    out, blocks = [], []
    for chunk, h in zip(chunks, hashes):
        part = c.compress(chunk) + c.flush(zlib.Z_FULL_FLUSH)
        out.append(part)
        blocks.append((h, len(part)))
    out.append(c.flush(zlib.Z_FINISH))
    return 8, b''.join(out), blocks

class Writer:
    def __init__(self, when):
        self.out = bytearray()
        self.entries = []
        self.time, self.date = when

    def add(self, name: str, data: bytes, descriptor=True):
        method, packed, blocks = pieces(name, data)
        raw = name.encode('utf-8')
        at = len(self.out)
        crc = zlib.crc32(data)
        if descriptor:
            need, flags = VERSION, DESCRIPTOR
            self.out += struct.pack('<IHHHHHIIIHH', 0x04034B50, need, flags, method, self.time, self.date, 0, 0, 0, len(raw), 0) + raw
            self.out += packed
            self.out += struct.pack('<IIQQ', 0x08074B50, crc, len(packed), len(data))
        else:
            need, flags = 20, 0
            self.out += struct.pack('<IHHHHHIIIHH', 0x04034B50, need, flags, method, self.time, self.date, crc, len(packed), len(data), len(raw), 0) + raw
            self.out += packed
        self.entries.append((raw, need, flags, method, crc, len(packed), len(data), at))
        return 30 + len(raw), blocks

    def close(self) -> bytes:
        cd_at = len(self.out)
        for raw, need, flags, method, crc, csize, size, at in self.entries:
            self.out += struct.pack('<IHHHHHHIIIHHHHHII', 0x02014B50, VERSION, need, flags, method, self.time, self.date, crc, csize, size, len(raw), 0, 0, 0, 0, 0, at) + raw
        cd_size = len(self.out) - cd_at
        n = len(self.entries)
        z64_at = len(self.out)
        self.out += struct.pack('<IQHHIIQQQQ', 0x06064B50, 44, VERSION, VERSION, 0, 0, n, n, cd_size, cd_at)
        self.out += struct.pack('<IIQI', 0x07064B50, 0, z64_at, 1)
        self.out += struct.pack('<IHHHHIIH', 0x06054B50, 0, 0, 0xFFFF, 0xFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0)
        return bytes(self.out)

def pack(files, when, content_types=CONTENT_TYPES) -> bytes:
    w = Writer(when)
    listed = []
    for name, data in files:
        lfh, blocks = w.add(name, data)
        parts = ''.join(f'<Block Hash="{h}"/>' if size is None else f'<Block Hash="{h}" Size="{size}"/>' for h, size in blocks)
        listed.append(f'<File Name="{name.replace("/", chr(92))}" Size="{len(data)}" LfhSize="{lfh}">{parts}</File>')
    blockmap = ('<?xml version="1.0" encoding="UTF-8" standalone="no"?>\r\n'
                '<BlockMap xmlns="http://schemas.microsoft.com/appx/2010/blockmap" xmlns:b4="http://schemas.microsoft.com/appx/2021/blockmap" '
                'IgnorableNamespaces="b4" HashMethod="http://www.w3.org/2001/04/xmlenc#sha256">' + ''.join(listed) + '</BlockMap>')
    w.add('AppxBlockMap.xml', blockmap.encode('utf-8'))
    w.add('[Content_Types].xml', content_types.encode('utf-8'), descriptor=False)
    return w.close()

def content_files(content: Path):
    found = [p for p in content.rglob('*') if p.is_file()]
    order = sorted((p for p in found if p.parent != content), key=lambda p: p.relative_to(content).as_posix()) + sorted(p for p in found if p.parent == content)
    return [(p.relative_to(content).as_posix(), p.read_bytes()) for p in order]

if __name__ == '__main__':
    day = sys.argv[3] if len(sys.argv) > 3 else '2026-12-21'
    Path(sys.argv[2]).write_bytes(pack(content_files(Path(sys.argv[1])), dos_time(day)))
    print(sys.argv[2])
