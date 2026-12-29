# 0037: The first page and the first bytes

Status: proposed (2026-12-29)

Extends ADR 0012 (pages) and ADR 0018 (memory). The API stays as it is.

## Context
On a server whose library lies on disks that turn, the list of the pages of a comic of 200 pages took 2.5 to 5 seconds the
first time, and each page that was not cached about as long again before anything was decoded. A phone that is 185 ms away waits
for the list before it asks for a page. Such a disk needs about 10 ms for each jump to another place, so the reads of the server
were counted: 211 places for a list, and 212 for one page.

## Decision

**An archive is listed from its directory.** For a zip that is the end of the file, read at once: 2 jumps (the first bytes say
what kind of file it is). Before, the header in front of every entry was read as well. A 7z has its directory at the end too.
A tar and a RAR have none: their headers are read one by one, once (below). `ComicInfo.xml` is read by the scan only;
it used to be unpacked for every list and page, which in a solid archive means everything in front of it.

*What is believed in a zip:* the directory, for which entries there are and for their names, sizes, compression and checksums.
The header in front of an entry only says where its bytes begin. What comes out must have the size and the checksum that the
directory promised. So:

| | |
|---|---|
| the two disagree about name, size or method | the directory counts (as before) |
| the directory points past the end of the file | the archive is refused (as before) |
| the header in front of one page is damaged | that page is an error (422); before, the whole comic was |
| the data of a page is damaged | that page is an error (as before) |
| too many entries or pages, a page over 32 MiB, a zip bomb | refused, by what the directory declares (as before) |
| an entry gives more than it declares | cut off there, an error (as before) |
| an encrypted entry | listed, an error when read (as before); a RAR with one is refused |

**What the directory said is kept**: the pages and where each one is, in the page cache, in the folder of the file's
fingerprint (`index`, about 28 KB for 200 pages). A later opening reads nothing of the archive, also after a restart, and
a page costs one jump. The index holds for the very file it was made from: it names the file's size, time and inode, and a file that
is replaced gets a new one at once, before any scan. One that is cut short or of another version is not there.
Like everything in that cache it may be deleted at any time.

**A page of a solid archive (7z, RAR) is sent as soon as it is unpacked.** The rest is unpacked meanwhile. Before, the
first page waited for the last.

**A heavy page is sent as a JPEG also when it is not wider than asked**: from 1 MB on, PNG or JPEG, quality 90 with full colour
resolution, if that saves at least a third; otherwise the original, and that is noted so that it is not tried
again. Never without `width`, never an animated PNG. It is cached like a scaled page. The original and the JPEG have
different `ETag`s, and a client that has either keeps it. Pages without colour become gray JPEGs, also when scaled.

**Pages to read go before small pictures** (`api::decoding`). Thumbnails of pages (up to 400 pixels wide) and of covers wait until
nobody waits for a page, for 2 seconds at most, and take no room in memory while they wait. A page waits for at most
two of them that had already begun. Two requests for the same copy make it once.

**Answers are sent at once** (`TCP_NODELAY`). Without it the system holds back the last piece of every answer that is written in
more than one step until the client has confirmed the ones before: one more trip to the phone and back for every page and
every range of a book (44 ms for a range of 4 KB even on the same machine).

**A piece of a book is cheap**: the file, whether the user may have it and where its library is are one query (`Access::located_file`),
and up to 64 KB are read before the answer starts and leave with its headers. Every request is still checked: access can
be taken away between two pieces.

## Measured
Synthetic comics of 204 pages, 290 to 460 MB, the first page a colour PNG of 3.8 MB; a release build on a busy machine, with
every read of a library file counted and made as slow as on a cold disk (12 ms for a jump, 0.9 ms for the 128 KB that follow).

| | before | after |
|---|---|---|
| list of a CBZ, first / again | 2,559 ms, 211 places / 33 ms | 28 to 38 ms, 2 places / 2 to 25 ms, none |
| list of a CBT, first / again | 2,528 ms, 206 places / 19 ms | 2,581 ms, 206 places / 5 ms, none |
| page of a CBZ at `width=1280`, not cached | 2,565 to 2,755 ms, 212 places | 127 to 427 ms, 1 place |
| the 3.8 MB page at `width=1280`, cached | 52 ms, 3,765 KB | 3 to 15 ms, 738 KB |
| thumbnail of a page, not cached | 2,593 ms, 212 places | 64 to 178 ms, 1 place |
| solid RAR, 60 pages, 90 MB: list / then the first page | 2,728 ms (all 90 MB read) / 2,428 ms | 793 ms (1 MB) / 280 ms |
| the same as 7z | 2,212 ms (all 90 MB read) / 4,171 ms | 46 ms / 350 ms |
| a page, 4 neighbours and 8 thumbnails at once: the page | 3,150 ms | 280 to 296 ms |
| the same behind 24 small pictures that came first | 4,640 to 4,970 ms | 370 to 400 ms |
| a range of 4 KB of an EPUB on an open connection | 44 ms, 1.5 ms of CPU | 0.9 ms, 0.9 ms of CPU |

What the disk no longer takes is mostly the decoding. Scaling divides nothing any more and gives the same bytes: a scan of 2000 × 2970
to 1280 pixels wide 180 → 105 ms, a gray PNG 59 → 8 ms for the scaling alone.

Heavy pages (1280 × 1900; PSNR over all samples, SSIM of the luminance with a Gaussian window of 1.5 pixels, its mean and its worst
hundredth):

| | original | JPEG 90 | PSNR | SSIM | JPEG 85 | WebP 85 | WebP without loss |
|---|---|---|---|---|---|---|---|
| colour cover, PNG | 3,765 KB | 770 KB (20%) | 36.6 dB | 0.956 / 0.865 | 574 KB | 226 KB | 3,505 KB |
| manga page with paper grain, gray PNG | 1,432 KB | 899 KB (63%) | 38.8 dB | 0.964 / 0.878 | 740 KB | 559 KB | 1,343 KB |
| clean manga page, gray PNG | 351 KB | 781 KB (222%) | 42.5 dB | 0.998 / 0.959 | 674 KB | 468 KB | 335 KB |
| cover of a test book, saved as PNG | 814 KB | 212 KB (26%) | 49.6 dB | 1.000 / 0.994 | 196 KB | 144 KB | 391 KB |

(Encoded with Pillow, to compare the formats; the server's own encoder makes 738 KB of the first and 885 KB of the second.)
What is lost in the first two is the grain. Clean line art and text, where a JPEG shows, stay exact because the JPEG is bigger.

## Memory
The bounds of ADR 0018 stay: four pages of at most 32 MiB in memory, of which two are decoded within 88 MiB each, so 240 MiB in the worst case.
Measured (`api/tests/page_memory.rs`, release build): one page at most 76 MB more, eight different ones at once 155 MB (the gate: 100
and 300), 1 MB kept afterwards; the server on the test library as before, 28 MB at the peak of a scan and 20 when idle.
Kept indexes are files; while a request reads one it holds about 0.1 MB for 200 pages.

## Rejected
- **The index in the database, made by the scan.** It would make the very first opening of a tar or RAR fast too, but it puts some
  10 KB per comic in every backup, needs a migration, and nothing for the comics that are already there without reading all of them
  again. For a zip the first opening is two jumps anyway.
- **The index in memory.** Reading 28 KB from the cache is faster than anything it would save.
- **WebP.** Encoding it with loss needs a C library (ADR 0012 has none). Without loss the pure Rust encoder and even libwebp save 5 to 10%.
- **A JPEG whenever it is smaller.** Clean line art is *smaller* as a PNG and exact; a saving of a tenth is not worth a second loss.
- **Making a thumbnail out of the scaled page that is already cached**: half of them would need no read of the library, but the
  bytes behind an `ETag` would depend on who came first.
- **Sending a stored zip entry straight from the file**, without holding it in memory: nobody would check it.
- **Remembering for some seconds who may read a file**: the query takes a tenth of a millisecond.

## Consequences
- The first opening of a tar or a RAR still takes one jump per page, once.
- The scan no longer notices a damaged header inside a zip; whoever opens that page does.
- A solid archive that breaks in the middle shows the pages before that place while it is being unpacked, and none
  afterwards.
