"""Make the small files of fixtures/phone/ (books from the phone, ADR 0024).

Everything here is written by this script: no third-party content. The Android app and the server
scanner are both tested against these files and against `expected.json`; after a change run

    python fixtures/phone/make.py
    MOREADER_UPDATE_FIXTURES=1 cargo test -p scanner --test phone_fingerprints   # in server/

(the second also writes comic.cbr and the fingerprints).
"""

import struct
import zipfile
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent


def png(red: int, width: int = 20, height: int = 30) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\0" + bytes((red, 40, 200)) * width for _ in range(height))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def write_zip(name: str, entries: list[tuple[str, bytes]]) -> None:
    with zipfile.ZipFile(HERE / name, "w") as z:
        for path, data in entries:
            info = zipfile.ZipInfo(path, date_time=(2020, 1, 1, 0, 0, 0))
            z.writestr(info, data)


def epub() -> None:
    opf = """<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:moreader-phone-fixture</dc:identifier>
    <dc:title>The Phone &amp; the Book</dc:title>
    <dc:creator>Ada Example</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c1" href="text/c1.xhtml" media-type="application/xhtml+xml"/>
    <item id="art" href="images/cover%20art.png" media-type="image/png" properties="cover-image"/>
  </manifest>
  <spine><itemref idref="c1"/></spine>
</package>
"""
    container = """<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>
"""
    page = '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>1</title></head><body><p>Hello.</p></body></html>'
    nav = '<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>n</title></head><body><nav epub:type="toc"><ol><li><a href="text/c1.xhtml">One</a></li></ol></nav></body></html>'
    write_zip(
        "book.epub",
        [
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", container.encode()),
            ("OPS/book.opf", opf.encode()),
            ("OPS/nav.xhtml", nav.encode()),
            ("OPS/text/c1.xhtml", page.encode()),
            ("OPS/images/cover art.png", png(10)),
        ],
    )


def pdf() -> None:
    title = "﻿Phone PDF – notes".encode("utf-16-be").hex().upper()
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] >>",
        b"<< /Title <" + title.encode() + b"> /Author (Grace \\(G.\\) Example) >>",
    ]
    out = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, body in enumerate(objects, 1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % number + body + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    out += b"".join(b"%010d 00000 n \n" % o for o in offsets)
    out += b"trailer\n<< /Size %d /Root 1 0 R /Info 4 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, xref)
    (HERE / "doc.pdf").write_bytes(bytes(out))


def mobi() -> None:
    title = b"A MOBI from the phone"
    cover = png(90)
    exth_records = [(100, b"Herman Example"), (201, struct.pack(">I", 0))]
    body = b"".join(struct.pack(">II", kind, 8 + len(data)) + data for kind, data in exth_records)
    exth = b"EXTH" + struct.pack(">II", 12 + len(body), len(exth_records)) + body
    exth += b"\0" * (-len(exth) % 4)
    text = b"Call me Ishmael."
    name_offset = 16 + 232 + len(exth)
    palmdoc = struct.pack(">HHIHHHH", 1, 0, len(text), 1, 4096, 0, 0)
    header = b"MOBI" + struct.pack(">IIIII", 232, 2, 65001, 1234, 6)
    header += b"\xff" * 4 * 10
    header += struct.pack(">III", 2, name_offset, len(title)) + struct.pack(">HBB", 0, 0, 9)
    header += struct.pack(">IIII", 0, 0, 6, 2)  # ..., version, first image record
    header += b"\0" * 16 + struct.pack(">I", 0x40)  # EXTH flags
    header += b"\xff" * (232 - len(header))
    record0 = palmdoc + header + exth + title + b"\0\0"
    records = [record0, text, cover]
    db = bytearray(b"a_mobi_from_the_phone".ljust(32, b"\0"))
    db += struct.pack(">HHIIIIII", 0, 0, 0, 0, 0, 0, 0, 0)
    db += b"BOOKMOBI" + struct.pack(">IIH", 0, 0, len(records))
    offset = len(db) + 8 * len(records) + 2
    for index, record in enumerate(records):
        db += struct.pack(">II", offset, index)
        offset += len(record)
    db += b"\0\0" + b"".join(records)
    (HERE / "book.mobi").write_bytes(bytes(db))


def fb2() -> None:
    import base64

    xml = f"""<?xml version="1.0" encoding="windows-1251"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
  <description>
    <title-info>
      <author><first-name>Лев</first-name><last-name>Пример</last-name></author>
      <book-title>Телефонная книга</book-title>
      <coverpage><image l:href="#cover.png"/></coverpage>
    </title-info>
  </description>
  <body><section><p>Привет.</p></section></body>
  <binary id="cover.png" content-type="image/png">{base64.b64encode(png(130)).decode()}</binary>
</FictionBook>
"""
    (HERE / "book.fb2").write_bytes(xml.encode("windows-1251"))
    write_zip("zipped.fb2.zip", [("zipped.fb2", xml.encode("windows-1251"))])


def comic() -> None:
    info = b'<?xml version="1.0"?><ComicInfo><Title>Phone Comic</Title><Writer>Pia Example</Writer></ComicInfo>'
    write_zip(
        "comic.cbz",
        [
            ("pages/10.png", png(3)),
            ("pages/2.png", png(2)),
            ("pages/1.png", png(1)),
            ("__MACOSX/pages/1.png", png(200)),
            ("pages/.hidden.png", png(201)),
            ("ComicInfo.xml", info),
        ],
    )


def id3v2(frames: dict[str, str]) -> bytes:
    body = b""
    for key, value in frames.items():
        data = b"\x03" + value.encode()
        body += key.encode() + struct.pack(">I", len(data)) + b"\0\0" + data
    size = len(body)
    syncsafe = bytes(((size >> shift) & 0x7F) for shift in (21, 14, 7, 0))
    return b"ID3\x04\x00\x00" + syncsafe + body


def mp3_frames(count: int, tone: int) -> bytes:
    # MPEG1 layer III, 128 kbit/s, 44.1 kHz: 417 bytes a frame, no padding.
    return (b"\xff\xfb\x90\x64" + bytes((tone,)) * 0 + b"\0" * 413) * count


def mp3() -> None:
    def track(name: str, number: int, title: str, frames: int, extra: bytes = b"") -> None:
        tags = {"TIT2": title, "TALB": "The Phone Sessions", "TPE1": "Nina Example", "TRCK": str(number)}
        (HERE / name).write_bytes(id3v2(tags) + mp3_frames(frames, number) + extra)

    track("track1.mp3", 1, "One", 40)
    track("track2.mp3", 2, "Two", 30)
    retag = {"TIT2": "Another title entirely, much longer than the first one", "TALB": "Renamed"}
    v1 = b"TAG" + b"v1 title".ljust(125, b"\0")
    (HERE / "track1-retagged.mp3").write_bytes(id3v2(retag) + mp3_frames(40, 1) + v1)


def main() -> None:
    epub()
    pdf()
    mobi()
    fb2()
    comic()
    mp3()


if __name__ == "__main__":
    main()
