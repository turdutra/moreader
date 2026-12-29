# 0035: Opening a book on a phone whose server is far away

Status: proposed (2026-12-29). Changes how ADR 0013 ("How Readium gets authenticated bytes") fetches an EPUB that is not on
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
opened with (package file, contents, style sheets, fonts) and the chapter it opens at are fetched first, as HTTP ranges; the
rest follows when a page is on screen, two parts of 2 MB at a time, from where the reader is. Then it is the cached copy it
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

**An ebook's place is asked for beside its download**, and what the book's page was just told of its files is not asked again.

**A book is opened once.** Describing the same book again (a setting changed, a question came up) no longer parses it anew.

**A PDF is parsed without a picture of its first page.** Readium's parser draws one each time, as large as the page is on
paper at the density of the screen (68 MB for A4 on a 420 dpi phone), and hashes the whole file; the reader uses neither.

**Screens fade in 150 ms, tabs not at all**, instead of the navigation library's 700 ms. A comic's page slides in 200 ms after a
tap, not in 390. "Remove animations" of the phone makes them none.

**A test app** (`assemblePerf`, `app.moreader.perf`) sits beside the real one and writes timing marks to the log;
`android/tools/perf.py` drives it. In every other build the marks are inline functions with empty bodies.

**An update brings its profile.** The release has the profile Gradle makes for each APK (`.dm`), and the updater puts it into the
same installation session (Android 9 on): Android compiles the app while it installs it, not some night later. It is only
advice: missing, unreadable, or refused by Android, the APK is installed alone. Worth about 60 ms at a cold start (167 to 107 ms on
the phone) until that night, and nothing for opening books. The updater that asks for it has to be installed first: the first
update to gain is the one after it.

## Consequences
- Round trips before the first image of a comic is asked for (tests, a server 200 ms away): 4 before; now 0 for one read here
  before, 1 for one that was only looked at, 2 for one that is not known here.
- The times on the phone with all this are not measured yet.
- An EPUB that shows its first page is not yet a book that can be read without the server: for the seconds until the rest is
  here, a chapter further on may have to wait. Reading aloud waits for all of it.
- A place that changed on another device within the last seconds is a question in a comic where it used to be a jump.

## Rejected
- **PDF in parts, for now**: PDFium needs a file descriptor that can wait (`StorageManager.openProxyFileDescriptor`), and Readium's
  page view opens the file by its path and hashes all of it first. It would take a page view of our own.
- **Fetching the first page when a book is looked at**: the fastest of all, but it costs data and work of the server for books
  nobody opens. For the owner to decide.
- **More connections kept open**: of use over plain http only, and after a change of network each is one more that is dead
  (tried: recovery after an outage took over 20 s in the tests).
- **Making the `.dm` on the phone** from the profile inside the APK: its format is Android's own business; Gradle writes the right one.
- **Going on with a download after the book was closed**: data for a book that was only looked into.
