#!/usr/bin/env python3
"""Builds the tiny EPUB the reader tests open: feature/reader/src/test/resources/fixtures/mini.epub.

The text is public domain: the first paragraph of Jane Austen's "Pride and Prejudice" (1813), then
filler sentences written for this test so that every chapter spans several Readium positions. It is
deterministic (fixed timestamps), so rerunning it leaves the file byte-identical.

    python tools/make_test_epub.py
"""
import zipfile
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "feature/reader/src/test/resources/fixtures/mini.epub"
STAMP = (1980, 1, 1, 0, 0, 0)

AUSTEN = (
    "It is a truth universally acknowledged, that a single man in possession of a good fortune, must be "
    "in want of a wife. However little known the feelings or views of such a man may be on his first "
    "entering a neighbourhood, this truth is so well fixed in the minds of the surrounding families, "
    "that he is considered the rightful property of some one or other of their daughters."
)

# (file path inside the zip, manifest href, title)
CHAPTERS = [
    ("OEBPS/ch1.xhtml", "ch1.xhtml", "Chapter 1"),
    ("OEBPS/ch2.xhtml", "ch2.xhtml", "Chapter 2"),
    # A space in the name: the manifest says %20, the web client's section id has the space.
    ("OEBPS/text/chapter 3.xhtml", "text/chapter%203.xhtml", "Chapter 3"),
]


def paragraphs(chapter: int) -> str:
    out = []
    for n in range(1, 9):
        text = AUSTEN if n == 1 and chapter == 1 else (
            f"Paragraph {n} of chapter {chapter}. This sentence is filler so the chapter is long enough to "
            "span several reading positions. " * 4
        )
        out.append(f"<p>{text}</p>")
    return "\n".join(out)


def page(title: str, body: str) -> str:
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="en">\n'
        f"<head><title>{title}</title></head>\n<body>\n<h1>{title}</h1>\n{body}\n</body>\n</html>\n"
    )


def build() -> None:
    OUT.parent.mkdir(parents=True, exist_ok=True)
    manifest = "".join(
        f'<item id="c{i}" href="{href}" media-type="application/xhtml+xml"/>' for i, (_, href, _) in enumerate(CHAPTERS, 1)
    )
    spine = "".join(f'<itemref idref="c{i}"/>' for i in range(1, len(CHAPTERS) + 1))
    opf = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">\n'
        '<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">'
        '<dc:identifier id="id">urn:moreader:test:mini</dc:identifier>'
        "<dc:title>Mini Book</dc:title><dc:language>en</dc:language><dc:creator>Test Author</dc:creator>"
        '<meta property="dcterms:modified">2026-01-01T00:00:00Z</meta></metadata>\n'
        f'<manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>{manifest}</manifest>\n'
        f"<spine>{spine}</spine>\n</package>\n"
    )
    items = "".join(f'<li><a href="{href}">{title}</a></li>' for _, href, title in CHAPTERS)
    nav = page("Contents", f'<nav epub:type="toc"><ol>{items}</ol></nav>')
    container = (
        '<?xml version="1.0"?>\n<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
        '<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>'
        "</rootfiles></container>\n"
    )
    with zipfile.ZipFile(OUT, "w") as z:
        def add(name: str, data: str, compress: int = zipfile.ZIP_DEFLATED) -> None:
            info = zipfile.ZipInfo(name, STAMP)
            info.compress_type = compress
            z.writestr(info, data)

        add("mimetype", "application/epub+zip", zipfile.ZIP_STORED)
        add("META-INF/container.xml", container)
        add("OEBPS/content.opf", opf)
        add("OEBPS/nav.xhtml", nav)
        for i, (path, _, title) in enumerate(CHAPTERS, 1):
            add(path, page(title, paragraphs(i)))
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes)")


if __name__ == "__main__":
    build()
