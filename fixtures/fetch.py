"""Download the public domain test library into fixtures/library/ (git-ignored).

Run with `just fixtures`. Safe to run again: files already present and valid are skipped.
The layout is deliberately messy (loose files, odd names, a split MP3 audiobook), like a
real library (ADR 0004). Sources: Project Gutenberg and LibriVox (both public domain).
"""

import hashlib
import sys
import urllib.request
import zipfile
from pathlib import Path

LIBRARY = Path(__file__).resolve().parent / "library"
# Other formats (ADR 0012), kept out of the library so the counts of the library tests stay.
FORMATS = Path(__file__).resolve().parent / "formats"
USER_AGENT = "moreader-fixtures/0.1"
GUTENBERG = "https://www.gutenberg.org/cache/epub/{id}/pg{id}.epub"
GUTENBERG_MOBI = "https://www.gutenberg.org/cache/epub/{id}/pg{id}.mobi"
ARCHIVE = "https://archive.org/download/{item}/{name}"

# (path in library, url, sha1 or None). Gutenberg rebuilds its EPUBs now and then, so they
# have no fixed hash; they are checked to be valid EPUB (zip) files instead.
FILES = [
    ("pg11.epub", GUTENBERG.format(id=11), None),  # loose, Gutenberg file name
    ("Mary Shelley/Frankenstein.epub", GUTENBERG.format(id=84), None),
    ("Poe - The Raven.epub", GUTENBERG.format(id=17192), None),
    (
        "The Raven and The Philosophy of Composition/ravenphilosophy_00_poe_64kb.mp3",
        ARCHIVE.format(
            item="the_raven_and_the_philosophy_of_composition_1711_librivox",
            name="ravenphilosophy_00_poe_64kb.mp3",
        ),
        "c5039adc6e52664f3cb1e6e45370ed09229666c1",
    ),
    (
        "The Raven and The Philosophy of Composition/ravenphilosophy_02_poe_64kb.mp3",
        ARCHIVE.format(
            item="the_raven_and_the_philosophy_of_composition_1711_librivox",
            name="ravenphilosophy_02_poe_64kb.mp3",
        ),
        "5d989d6fe5fee68a1ca932f858418c793f150f79",
    ),
    (
        "the_raven_librivox.m4b",  # loose single-file audiobook
        ARCHIVE.format(item="raven", name="the_raven_librivox.m4b"),
        "8ca492a17502d6807ad788485b34f2349c0277e9",
    ),
]


# (path in FORMATS, url). Rebuilt by Gutenberg now and then: checked to be a MOBI, not hashed.
FORMAT_FILES = [
    ("pg17192.mobi", GUTENBERG_MOBI.format(id=17192)),  # The Raven, a real MOBI with a cover
]


def sha1(path: Path) -> str:
    h = hashlib.sha1()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def valid_mobi(path: Path) -> bool:
    """A PalmDB file of type BOOK/MOBI: 'BOOKMOBI' at byte 60."""
    if not path.is_file():
        return False
    with path.open("rb") as f:
        return f.read(68)[60:68] == b"BOOKMOBI"


def valid(path: Path, expected_sha1: str | None) -> bool:
    if not path.is_file():
        return False
    # A download is checked as `<name>.part` before it is renamed: judge it by the final name.
    if path.name.removesuffix(".part").endswith(".mobi"):
        return valid_mobi(path)
    if expected_sha1 is not None:
        return sha1(path) == expected_sha1
    try:
        with zipfile.ZipFile(path) as z:
            return z.read("mimetype").strip() == b"application/epub+zip"
    except (zipfile.BadZipFile, KeyError):
        return False


def main() -> int:
    failed = 0
    wanted = [(LIBRARY / rel, rel, url, expected) for rel, url, expected in FILES]
    wanted += [(FORMATS / rel, f"formats/{rel}", url, None) for rel, url in FORMAT_FILES]
    for dest, rel, url, expected in wanted:
        if valid(dest, expected):
            print(f"ok       {rel}")
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        tmp = dest.with_suffix(dest.suffix + ".part")
        print(f"download {rel}")
        request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(request, timeout=60) as response, tmp.open("wb") as out:
            while chunk := response.read(1 << 20):
                out.write(chunk)
        if valid(tmp, expected):
            tmp.replace(dest)
        else:
            tmp.unlink(missing_ok=True)
            print(f"FAILED   {rel}: download did not pass the check", file=sys.stderr)
            failed += 1
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
