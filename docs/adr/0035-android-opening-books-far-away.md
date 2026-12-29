# 0035: Opening a book on a phone whose server is far away

Status: accepted (2026-12-29). Changes how ADR 0013 ("How Readium gets authenticated bytes") fetches an EPUB that is not on
the phone, and extends amendment 3 of ADR 0015 ("Local first") to comics that are read from the server.

## Context
The phone reaches the server at home over Tailscale: a question and its answer take 185 ms, whatever the server does.
Android ends the app often while it is in the background, so an app that was just started is the normal case. Timed that way
on a phone (Android 17, HTTP/2 over TLS, medians, worst in brackets), from the tap to the page:

| | |
| --- | --- |
| comic from the server | 3.2 s (5.4) |
| comic whose pages are on the phone | 0.8 s (9.1) |
| EPUB from the server: 0.7 MB / 22 MB / 110 MB | 2.4 to 4.2 s / 4.2 to 14.7 s / 11 to 21 s |
| PDF from the server: 2 MB / 4 MB | 2.6 to 6.8 s / 4.7 to 8.6 s |
| EPUB, PDF on the phone | 0.4 s, 0.3 to 0.5 s |
| any screen or tab, until it had faded in | 0.8 s, though it was drawn after 45 ms |

What the time was made of: answers waited for one after another; books downloaded whole before the first page; a comic's page
that waited for the page list (seconds, when the server opens the archive for the first time) and then shared the line with
twelve other images, one of them the same; and requests that took two round trips instead of one, because the phone held a
small packet back until the one before it was acknowledged (Nagle's algorithm, which OkHttp leaves on): 91% of those sent
within 25 ms of another.

## Decision
**Requests go out at once** (`TCP_NODELAY` on every socket of the app's one client).

**An EPUB opens while the rest of it is on its way** (`ArrivingBook`). Its beginning, the directory at its end, what every EPUB is
opened with (package file, contents, style sheets, fonts) and the chapter it opens at are fetched first, as HTTP ranges, the
first two of them only 16 KB each (TCP begins with some 12 KB and doubles that with every round trip: 128 KB took two trips
more); the rest follows when a page is on screen, two parts of 2 MB at a time, from where the reader is. Then it is the cached copy it
always was.
- The file has its full length from the start, with holes. Whoever reads an entry waits until its bytes are there
  (`ArrivingArchive`: the spans come from the zip's own directory). A zip that is not a plain one is waited for as a whole.
- All parts are of one file: each answer must have the strong `ETag` of the first and the size the server listed. If not, the
  book is fetched again as a whole and opens where it was.
- It is a `.arriving.part` file with a name of its own until it is whole, which nothing takes for a book. What is not whole when
  the reader is left is deleted; what a process that ended left behind goes at the next such opening.
- Before the first page a server that is away is said at once, as before. After it, what is missing is asked for again
  (1, 2, 5, 10 s), and the page that waits says so. A 404 closes the book.
- MOBI, AZW3 and FB2 (foliate-js reads the whole file), PDF (see below) and servers without ranges: whole, as before.

**A streamed comic opens from what the phone knows of it**, as a downloaded one does: title, series, direction and number of
pages are stored when its book is looked at, the place when it is read. The page is asked for at once; the server is asked for
the place at the same moment, and for the rest after the page.
- A later place of another device is offered with the same question as in a downloaded comic. It is not jumped to, and
  nothing here is sent over it. (Before, the comic opened there. The sync at the start of the app usually has it already.)
- Without a stored place the server is asked for it first; it may know one.
- The page list is not waited for when the number of pages is known: it says little more. It replaces the counted pages when
  it comes. A place beyond the counted pages waits for it: page 200 must not become page 180.
- With the server away the comic does not open, and says why. If the server says that it is not there for this user any more, it
  closes.

**The page on screen has the line to itself**, then the pages around it, then the thumbnails. No image is downloaded twice at the
same time. Covers and pages queue among themselves (6 at a time each), not before what a screen waits for.

**The books that are read at the moment are ready before they are tapped** (`ContinueAhead`; the owner: "only recent ones"). While
the Library is on screen, the page the user is at and the two after it are fetched into the comic reader's own page cache, at the
width it will ask for. Of an EPUB only the list of its files is asked for: its first pieces are a file with holes that belongs to
one opening, and keeping them safely for later would need rules of its own.
- *Which:* of the first three entries of the Continue row those read within the last 14 days, comics and EPUBs, not on the phone.
  No other takes the place of one that does not qualify.
- *When:* on an unmetered network, without data saver or battery saver, the server there, the app in front, the sync done (so
  another device's later place counts), and nothing on the line for a second. One page after the other, each only when the line is
  free. Any tap that leads to a book ends it, in the middle of a page too.
- *How much:* at most 9 pages and 8 MB in one start of the app; a page is 175 to 700 KB, seldom 1.6 MB. Each is asked for once. For
  one comic that is being read this is 0.5 to 2 MB when its place has moved since the last time, and nothing when it has not.
- *Nothing piles up:* what was made ready for a book and not opened goes when the book is not one of those any more, or when the
  user is at another page; it also counts in the page cache's 256 MB, and goes with it at sign-out.
- *It is not reading:* nothing is saved, sent or marked as begun.
- There is no setting for it: the limits are what a setting would be for.

**A page of an EPUB slides in 180 ms after a tap**, not in 300 (the owner: "a bit faster"). The 300 is a number inside Readium's
script. `QuickTurns` puts a slide of its own around the two functions Readium calls: they still work out where the next page is and
whether there is one. A turn during a slide goes on from where that one was going, so quick taps lose no page. Swipes are
Readium's as before, and "remove animations" gives none. If another version of Readium has no such functions, its own slide is used
(`QuickTurnsTest` then says so).

**An ebook's place is asked for beside its download**, and what the book's page was just told of its files is not asked again.

**A book is opened once.** Describing the same book again (a setting changed, a question came up) no longer parses it anew.

**A PDF is parsed without a picture of its first page.** Readium's parser draws one each time, as large as the page is on
paper at the density of the screen (68 MB for A4 on a 420 dpi phone), and hashes the whole file; the reader uses neither.

**Screens fade in 150 ms, tabs not at all**, instead of the navigation library's 700 ms. A comic's page slides in 200 ms after a
tap, not in 390. "Remove animations" of the phone makes them none.

**A test app** (`assemblePerf`, `app.moreader.perf`) sits beside the real one and writes timing marks to the log;
`android/tools/perf.py` drives it. In every other build the marks are inline functions with empty bodies.

## Consequences
- Round trips before the first image of a comic is asked for (tests, a server 200 ms away): 4 before; now 0 for one read here
  before, 1 for one that was only looked at, 2 for one that is not known here.
- On the same phone with the same books, before and after (medians; without what is said of the Continue row, the EPUB's first
  pieces and its page turns above, which came after this measurement):

  | from the tap to the page | before | after |
  | --- | --- | --- |
  | comic read here before, pages on the phone | 0.76 s | 0.19 s |
  | the same, pages from the server | 3.0 to 3.9 s | 1.3 s (2.6) |
  | comic only looked at, pages on the phone | 0.70 to 0.75 s | 0.35 to 0.54 s |
  | the same, pages from the server | 1.8 to 5.4 s | 1.4 to 5.4 s |
  | EPUB from the server: 0.7 MB / 22 MB / 110 MB | 2.6 / 13.2 / 16.9 s | 2.0 / 1.4 / 1.8 s |
  | tab; any other screen, until it has faded in | 0.78 s | 0.12 s; 0.25 s |
  | page turn in a comic | 0.40 s | 0.22 s |

  EPUBs and PDFs on the phone, the start of the app and scrolling are as they were.
- What is left of a comic's 1.3 s is one page on its way: 0.19 s until the first byte and 0.9 s for 694 KB, five round trips in which
  TCP doubles what it sends. Only the server's side can shorten that (a larger initial window, no slow start after a pause) or a
  smaller picture.
- An EPUB that shows its first page is not yet a book that can be read without the server: for the seconds until the rest is
  here, a chapter further on may have to wait. Reading aloud waits for all of it.
- A place that changed on another device within the last seconds is a question in a comic where it used to be a jump.

## Rejected
- **PDF in parts, for now**: PDFium needs a file descriptor that can wait (`StorageManager.openProxyFileDescriptor`), and Readium's
  page view opens the file by its path and hashes all of it first. It would take a page view of our own. A PDF that is not on the
  phone still takes as long as its download.
- **Fetching the first page of every book that is looked at**: data and work of the server for books nobody opens. Only the
  books that are read at the moment are made ready (above).
- **More connections kept open**: of use over plain http only, and after a change of network each is one more that is dead
  (tried: recovery after an outage took over 20 s in the tests).
- **Going on with a download after the book was closed**: data for a book that was only looked into.
- **A profile with every update** (the `.dm` Gradle makes for each APK, in the same installation session, so that Android compiles
  the app at once and not some night later): built, tested and left out. It saved about 60 ms of a cold start until that night
  (167 to 107 ms), nothing for opening books, and changed the release and the updater for a gain nobody notices.
