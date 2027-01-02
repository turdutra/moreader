# 0039: What similar apps do better

Status: accepted (2027-01-01; the owner asked for all of it). Built in slices on `feature/similar-apps`; `PROGRESS.md` says which are done.

Amends ADR 0029 (reading direction), 0016 (watching), 0011 (KOReader places), 0023 (statistics), 0012 and 0013 (readers).

## Context
About 25 similar projects were compared with moreader 0.4.1 (Audiobookshelf, BookOrbit, Kavita, Komga, Mihon, Readest, KOReader,
Voice, Storyteller, ...). The owner wants everything that came out of it, except what only some homes need (Kobo, OIDC) and what is
against the scope. Ebook and audiobook in step has its own record, ADR 0040.

**Code.** moreader is MIT. Code may come, with its notice, from MIT and Apache-2.0 projects (Komga, Stump, Lissen, Jelu, Bindery, Mihon,
Komelia, AndroidX). From GPL and AGPL projects (Audiobookshelf, Voice, Kavita, Readest, KOReader, BookOrbit) only ideas.

## Rules for every slice
- **Compact.** A new option goes into the sheet, menu or gear that is there already, with a default that needs no choice. No new tab.
- **Both languages**, and web and app alike unless the slice says otherwise. What works offline today keeps working offline.
- **Older servers:** the app asks for a new route only when `info.features` names it, or takes a `404` as "not there".
- A table or Room version is taken from the list below, so that branches do not collide.

| Slice | Server migration | Room version |
|---|---|---|
| 1 Audio player | | 16 |
| 2 Manga and series | 0026 | |
| 3 Time spent reading | 0027 | 17 |
| 4 KOReader places | | |
| 5 Audiobooks: matching, chapters; watching folders | 0028 | |
| 6 Import | 0029 | |
| 7 Ebook reader: type, pictures, words | 0030 | 18 |
| 8 Comic readers | | |
| 9 PDF in the app | | |
| 11 In step (ADR 0040) | 0031 | 19 |
| 12 Finding duplicates | 0032 | |
| 13 Repeated pages in comics | 0033 | 20 |

## Decision

### 1. The audio player
- **Going back a little after a pause:** under 10 s nothing, under 1 min 3 s, under 5 min 10 s, under 30 min 20 s, longer 30 s; never
  before the start of the chapter, and not after the listener jumped. One switch in the player's settings, on by default.
- **Speed belongs to the book.** A new book starts with the last speed chosen. So do *skip silence* and *louder* (app only). They are kept on
  the device, as the speed was.
- **Sleep timer.** When it ends, the place goes back by the length of the fade. From the fade until 30 s after the end, a shake or "play"
  starts it again (app). Earlier shakes do nothing: turning over in bed is not a wish. *Skip silence* is off for the last seconds of a
  chapter the timer waits for, or the last word is cut.
- **Headset and car:** "next" and "previous" skip by the chosen seconds, so that a wrong press does not lose the place. A switch gives the chapters back.
  "Play" with the app closed resumes the last book at its place and speed. The buttons show the seconds that were chosen.
- **Jumps can be undone.** A jump of more than a minute, and any jump to a chapter, a bookmark or along the bar, offers "Back to 1:23:45". The
  newest jumps and pauses of a book are in the chapter sheet ("Where I was"), 100 per book, on the device only.
- **Android Auto:** reading now, recently added, series, and downloads; chapters of a book; search; covers. Only what the account may see, and offline
  what is on the phone. The rules of who may connect (`ControllerPolicy`) stay: the car may choose a book, other apps may not.

### 2. Manga and series, on the server
- **Reading direction.** In this order: what a person set, what the file says, what the match says (AniList: made in Japan is right to
  left; made in Korea or China is a webtoon when its pages are tall strips), else left to right. Identifying again replaces only the third. This
  takes back "reading direction stays as the files say" of ADR 0029.
- **Names.** `cap`, `capítulo`, `edição` and the usual forms in Spanish, and volume and chapter marks in Japanese, Chinese and Korean. `v01-03` is volumes 1 to 3:
  the work keeps both ends (`volume_end`, `chapter_end`), sorts by the first and shows "1–3".
- **What is missing.** `SeriesDetail.completeness`: `{status, total_volumes, total_chapters, missing}` or null. `status` is `ongoing`, `finished`, `hiatus` or `cancelled`; totals
  from AniList or ComicInfo `Count`; `missing` lists the numbers between the first and the last one owned, and up to the total of a finished
  series. Books have it too, from whole numbers in `series_index`. Only gaps that are certain: none for a series with works that have no
  number, or when chapters and volumes are mixed. Worked out from the works the viewer may see. The series page says it in one line.

#### Decided while building (slice 2)
- **Long strips** are judged by the covers the server took from the files (`covers.width`, `height`): a comic's cover is its first page, and
  no page size is stored. Strips are a first page at least 2.5 times as high as wide, on most comics of the series that have one. A strip with
  an ordinary title page is not seen as one. Japanese strips are `webtoon`, not `rtl`.
- **A person's direction** is now a locked field (`reading_direction`). Unlocking it drops the value: the match fills it again at once, the
  file at the next scan. The update locks every `ltr` and `webtoon` (no file says those), and an `rtl` once the re-read file does not say it.
- **After the update** stored matches are filled again from the stored answers, and every comic file is read again at the next scan
  (`comic_reread`). Numbers and ranges follow the file. Title, subtitle and series follow only when the numbers changed and are not locked;
  works with more than one item, and with an applied provider record, keep theirs.
- **Missing and who sees it.** Only works the account may see count. A volume in a library it does not get, or above its age limit, is in
  `missing` like one that is nowhere, and nothing tells the two apart. The totals are AniList's public ones (none of an adult title for a
  limited account) or the `Count` of a visible file. Books the viewer hid themselves still count: they are not missing to them.
- **Gaps** of a finished series with a known total are counted from 1, not from the first number owned. A half (7.5) is an extra and fills
  nothing. A total is not used when the series is an omnibus or other renumbered edition by its name, or has a number above it.
- `completeness` has two more fields than above: `unit` (`volume`, `chapter`, `book`) and `have`, for "10 of 14 volumes".
- The app keeps no range on a phone's own copy of a work: offline, and on library cards, the label shows the first number; the title shows both.

### 3. Time spent reading
- The readers time what is read: a page that was open less than 3 s does not count, one that was open longer than 2 min counts as 2 min, and the clock
  stops when the screen goes away. Read aloud counts as reading. Chunks go through the outbox as listening does: `POST /api/v1/items/{id}/reading`
  `{started_at, seconds, words, client_id}`, `words` null for comics and PDFs without text. Visiting a clipping and "Just look" are not timed.
- **Time left** in the chapter and the book, where the reader shows the place: from the reader's own pace (the median of the last 50 pages, on the device),
  from 5 pages on. Nothing is shown before that. Comics count pages. One switch in the reading settings.
- `JournalSummary` and `ScopeInfo` gain `hours_read`. `GET /api/v1/me/activity?year=&tz_offset_minutes=` answers
  `{days: [{date, read_s, listened_s}], current_streak, longest_streak}`. The Journal's statistics show the hours, the days as a calendar
  and the streak, and, from December on and for past years, a card "Your year".

Decided while building it:
- **A page is a screen.** A spread or a two-column screen is one: 3 s and 2 min are for the screen, and its time is divided by its pages
  for the pace. In scroll mode a screen lasts until less than half of it is left. Words and page times count when the page is left by
  turning it, forwards or back; a jump, a change of layout or closing the book counts the time only. The same table of cases holds the web's
  and the app's tracker (`web/src/lib/reading/tracker.table.json`).
- **Read aloud** counts the time it speaks, without the 2 min limit; its pages give words and no pace.
- **Words.** The web ebook reader counts the text on screen (foliate-js gives its range), and so does the app for MOBI and FB2. For EPUB in
  the app, Readium gives no text, so it is the words of the chapter times the screen's share of it. The web counts a PDF page's text layer; the
  app has none for PDFs, and comics have none anywhere: `words` is null.
- **Time left** is in screens: the chapter's from the screen's share of the chapter (the spine file), the book's from that share of the book. A
  chapter of one screen takes the share of the last full one. The switch is kept on the device: Settings, Reading (web), and the settings
  sheets of both readers (app), one value.
- **Streaks:** a day counts from one minute read and listened together, on the reader's clock. `current_streak` is about today, whatever `year`
  says; `longest_streak` is the longest with a day in `year`, counted whole. A chunk belongs to the day it started on.
- **Best rated** in "Your year" comes from `ScopeInfo.best_rated` (at most 3). Hours there are read and listened together.
- A server without the routes answers 404: the app drops the chunk and shows no calendar. No `info.features` entry.

### 4. KOReader places in EPUBs
- KOReader sends the exact place (`/body/DocFragment[12]/body/p[4]/text()[1].37`). The server turns it into `href`, `progression` and the words
  around it, and the other way round a place of the web or the app into KOReader's form, so that KOReader opens there.
- It happens on the server alone, in code without IO over the text of one chapter. When the book cannot be read as it expects, or the place is
  not found, everything stays as in ADR 0011: the percentage one way, KOReader's own place the other.
- The rules against moving a place backwards (ADR 0011, 2026-12-31) stay; with a known place the comparison is by place, not by percent.

### 5. Audiobooks, and new books
- **Matching** counts the duration: a candidate within 1 minute (or 1%) gains, one that is more than 10 minutes (and 5%) away is not applied by itself.
- **Chapters by ASIN** from Audnexus, for an audiobook whose files have none (or one per file without names), when the durations agree within 2%.
  Kept apart from those of the files (`source`), replaced when the match changes; nothing is written to a file. "Identify" shows nothing new.
- **Watching.** The server watches the library folders and scans a library when its files have been quiet for 30 s (at the latest after 10 min). The
  regular scan stays: a watch does not see what other machines write to a network share. When the system has no watches left, or the
  folder is not local, the log says so once. `MOREADER_WATCH=0` turns it off. ADR 0016 left this out; the regular scan is now the safety net, not the only way.

**Decided while building slice 5** (2027-01-01):
- The duration gain is 0.1 and needs title and author similarity of at least 0.8 each. At equal score the fitting edition is ranked
  first. An exact ASIN or ISBN match is applied whatever its length: the files name that record. A candidate that is too far off may
  still let another record of the same book (same title and author) behind it be applied. Our length is the sum of the item's files;
  none is used when one is unknown or two audio items of the work differ by more than 1%.
- "A name" is anything but a track number, `Track 2`, the file's name, or, for a single chapter, the book's title. Fetched chapters are
  kept beside those of the files (`chapters.source`), which are never deleted by the fetch. They go, in the same transaction, when the
  book's ASIN changes or is cleared, or it is marked "no match" (database triggers). Identifying it as a record without an ASIN keeps the
  book's ASIN, as everywhere else, and so the chapters.
- One request for each item, ASIN and length, in the matching job; a failed one waits as a failed match does (5 min doubling, up to a
  day) for as long as it takes. A list of one chapter is not used. Chapters that start after the item ends are dropped.
- Downloads: the app reads the chapter list again when it writes a download's manifest, and the route has no cache headers, so a later
  download has the new list. One that is on the phone already keeps the list it was saved with.
- Watching uses the `inotify` crate (ISC) and a small tree of its own, not `notify`: `notify` 9 keeps each folder's path three
  times, and 21,000 folders cost 27 MB (measured), on a server that is about 31 MB idle.
- Watching: one watch per library, libraries and folders looked at every 30 s (added, removed, gone, another file
  system mounted at or under them), a failed watch tried again every 10 min. A change counts when the database does not know it already,
  which is how the server's own deletes and restores, a `chmod`, and temporary files ask for no scan. A scan that skips files still
  being written is repeated after 65 s, up to 30 times in a row.
- Not seen or not tried: what other machines write to a network share mounted on the server; a hung network mount stalls the watching
  (not the server) until it answers; ZFS, SMB and the NAS were not tried.

### 6. Import from Goodreads and StoryGraph
- In the Journal's menu: choose the CSV file they export, see what was understood (how many books, found in the library, not in it, lines that
  cannot be read), then import. Dates, stars, reviews, status, and shelves (each can be left out).
- Books are matched by ISBN, then by title and author with the rules of ADR 0006. A book that is not in the library becomes a **gone book**
  (ADR 0014, 0023) that was never here: in the Journal of who imported it, in no catalogue, and joined with the file when one arrives.
- Nothing that is there is overwritten: an existing rating or review wins, a read with the same finish date is the same read. The same file twice adds
  nothing. An import can be taken back as a whole for 30 days, except what was changed since.
- The file is read in memory (at most 10 MB, 20,000 lines) and not kept. No provider is asked.
- Everybody who writes waits for an import, so a file cannot make it long (2027-01-02): at most 200 reads of one book and 100,000 in all, and a title that
  more than 200 books have is not matched by title and author.

### 7. The ebook reader
- **Type:** the web reader gets the four fonts of the app. "Justified" is one switch and hyphenates by the language of the book. A switch "Only for this book" keeps the settings with
  the book. Own fonts (TTF, OTF, WOFF2; at most 10 per account, 5 MB each) are uploaded in the reading settings and serve web and app.
- **Volume keys** turn pages, off by default, as in comics; while the book is read aloud they are the volume.
- **A picture** opens large with a tap, with zoom.
- **"Just look"** in the menu of the Read button opens a book without moving the place, timing it or marking it as being read.
- **Words.** "Look up" keeps the word, its sentence and the book, unless that is turned off in the language settings. The Journal's menu has the list: search,
  known or not, delete, export as CSV or for Anki. Private, like reviews. Offline through the outbox.

#### Decided while building (slice 7, server and web)
- **Words.** A word's `id` is a UUID; sending one the server has already is a repeated upload and counts nothing. Two look-ups are one word
  when the primary language and the word agree after NFC and lower case (accents count). The newest sentence and place win, and a look-up
  without them keeps the old ones. `work_title` is always shown; `work_id`, `item_id` and the place only while the account may see the book.
  At 20,000 words new ones are refused (`too_many_words`). The list searches word, sentence and title. The export has all words; a CSV cell
  that a spreadsheet would read as a formula starts with `'`.
- **Fonts.** The id is a number that is never used again, so a client may keep the file for a year. TTF and OTF need a table directory inside
  the file with a `head` table; WOFF2 a sound directory, and takes its name from the file's (its `name` table is compressed). Collections are
  refused. The web reader's OpenDyslexic comes from `@fontsource/opendyslexic` (SIL OFL 1.1, Latin; licence at
  `/licenses/OpenDyslexic-OFL.txt`): the app's copy is inside Readium, not in this repository.
- **Only for this book** covers font, size, line spacing, margins and justification, kept on the device for the 200 books used last. Theme and
  pages or scroll stay general.
- **Justified** is off by default, which leaves the book's own alignment. It never touches verse, headings, code, tables, or what the book
  marks as centred or right. Hyphenation needs a language: the chapter's, else the book's; a chapter without either is not hyphenated.
- **Pictures** smaller than 48 px either way, and those in links, do not open. A picture as wide as the page still turns it when its outer
  quarters are tapped, or a cover could not be left by tapping. They can be reached with Tab and opened with Enter.
- **Just look** is a visit (ADR 0023) that page turns do not end: no place, time or listening is sent. It is in the menu of the Read button for
  the format the button would open. Highlights, bookmarks and looked-up words are still kept: those are asked for.
- **A word's place** opens as a visit, like a clipping.

### 8. The comic readers
- **Cut margins:** white or black borders are found on the device, on the decoded page, and not shown. Clippings and bookmarks keep the
  coordinates of the whole page. **Split wide pages** in two, in reading order, when one page is shown at a time. **Colours:** brightness, warmth, grey. All in the settings sheet,
  kept per series.
- **Tall pages** are cut in strips, as Mihon does, and keep their sharpness; the memory limit counts for the whole page.
- **The next volume** is got ready near the end of this one.

### 9. PDF in the app
Google's `androidx.pdf` (beta) where the phone supports it: select, highlight, search, look up, clip, read aloud. **The present viewer stays the default**: it turns
pages, and the new one only scrolls (the owner's decision, 2027-01-02, after the new one had been the default for an hour). The switch "New PDF view" in the reading
settings of a PDF, where the phone supports it, is for those who want to select, highlight or listen.

- **Which phones.** Android 15, or Android 11 to 14 with SDK extension 13 of Android 12. Below that `androidx.pdf` 1.0.0-beta01 only draws pages
  (`areCorePdfApisAvailableInSdk` in `pdf-document-service`), so those phones keep the present reader and see no switch. Its manifests ask for API 28:
  `overrideLibrary`, and one check (`PdfSupport`) before any of its classes is used.
- **Nobody is locked out.** A failure to open, or the death of the parsing process, opens the present reader at the same page, once, and is noted in the crash reports
  (not for a locked or broken file, which gets the present messages). A small marker on the disk is written while a book is on screen in the new view and removed when it
  is left or goes to the background; found at the next opening, that file opens in the simple view, which is said once, with "Try the new view again".
- **Places** are the same in both views and on the web; highlights are stored as the web's PDF reader stores them and found again by their words.
- **The isolated process** creates the app's `Application` too: it does nothing there.
- **What the library cannot do** (beta01): turn pages sideways (it scrolls; a tap on the left or right side moves a page), give the outline (the contents come from
  Readium), say where in a page's text a selection is (found by searching for its first line), or be told to keep its own selection menu away (its entries are removed).

### 10. Voices: left out
A speech server of one's own (Kokoro and the like) for read aloud was built and not taken in (the owner, 2027-01-02): the voices of the phone and of the browser are
enough, and moreader stays at one container. The branch `feature/apps-10-voices` has it.

### 12. Finding duplicates
Added on 2027-01-01 (the owner), with 13. Today books are joined by themselves when the title and an author are the same and the formats differ (ADR 0006); nobody is told of
the copies that are left.
- **Admin, Libraries, "Find duplicates"** (beside "Merge duplicate books") lists groups of books that may be one, the surest first, each with its reason: **the
  same file twice** (fingerprint), **the same ISBN or ASIN**, **nearly the same title and the same author**. What each copy is: format, size, language, folder.
- When in doubt they are different: never one group for two volumes of a series, two languages, an abridged and a full reading, or a book and its audiobook alone.
- For each group: merge into one book, delete a copy (to the trash, where the library allows it, ADR 0030), or "These are different", which is remembered. Nothing happens by itself.
- It is worked out when the page is opened, from the database, without reading files.

Settled when it was built (the text above left it open):
- **Same file** means all the files of two items are the same, not one of them: audiobooks of one publisher may share a jingle.
  A single work with two such items is a group of its own, and "These are different" then remembers the items
  (`different_items`, beside `different_works`).
- **Also kept out by "These are different":** the files of one book never join the other at a later scan, as after a split
  (`unlinked_files`). A merge by hand still joins them and forgets it; what the merged book differed from, the one that stays
  differs from too. Books a person split apart are not suggested again (unless their files are the same).
- **Same ISBN or ASIN:** only numbers that can be one (ISBN check digit), and not one that more than 20 works share.
- **Nearly the same title:** no typing differences under 8 letters, one under 20, two from there, and only inside a word of five
  letters or more whose first and last letter agree. A series number that only one copy has does not keep two apart, unless a
  third copy has another one. Titles of collected or selected works are never compared by title.
- **A group's reason** is the least sure one that holds it together. An ebook and an audiobook appear only when linking would
  not join them by itself.
- **Left out:** what the admin hid (works and libraries, as in lists), works without a file on disk, and the trash.

### 13. Repeated pages in comics
Credits and advertisements of scan groups are the same picture in many volumes.
- **Found without opening pictures:** the directory of a CBZ, CBR or CB7 has the checksum and size of each page (ADR 0037 keeps them). The same pair in three or more comics of a
  series, among the first or last five pages, is a **suggestion**. CBT and folders have no checksums and are left out.
- **A person decides.** In the comic reader's menu "Hide this page", which says in how many comics it is; suggestions are on the series page's gear ("Repeated pages", with a
  picture of each). It changes the comic for everyone, so it is for those who may identify books (ADR 0022). Nothing is hidden by itself, and never a cover.
- **Hidden is not gone.** The file stays as it is and the page keeps its number, so places, bookmarks and clippings stay right: `PageInfo.hidden` tells the readers to skip it. "Show hidden
  pages" in the reader's settings brings them back, and a bookmark on such a page still opens it. Downloads know it too.

#### Decided while building (slice 13)
- **Two kinds of knowledge.** Whether a page is skipped is decided when the page list is made, from the checksums that the index of ADR
  0037 now keeps and the decisions (`hidden_pages`): a volume that arrives later, or a file that was replaced, needs no pass. The
  `page_marks` of the first and last five pages (never the cover) serve only suggestions and counts.
- **The marks are filled** by the scan that reads a comic (since 2027-01-02: its directory is open then, and a RAR has to be walked from end to end
  for it), when a page list is made, when suggestions or a count are asked for (at most 500 comics of the series then), and
  for what is left by a pass after every scan that reads one directory at a time, with a pause between. A tar is recognised by its first bytes and not
  listed (it has no checksums). The index version went from 1 to 2 for the checksums; old indexes of a tar are kept.
- **Threshold.** A suggestion is in at least three comics, and in all of them while the series has three to five. A comic is one file: two
  copies of a volume are two.
- **Scope.** A decision is for the series of the book, or the book when it has none. It follows the book (since 2027-01-02, migration 0036): a
  book that gets another series (a corrected name is another one), leaves it, or is merged or split keeps its pages hidden, and what was
  hidden in the old series is then hidden in the new one too. Deleting a series row deletes its decisions. A page without a checksum (CBT, a folder, a RAR with another hash) is hidden by its number in that very file, and
  a replaced file drops it.
- **A page hidden from the reader** is hidden wherever the series has the same picture, also in the middle of a comic. The count in the
  question knows only the first and last five pages: for a page elsewhere the question says so instead of claiming to be complete.
- **Who.** Those who may identify, also if they see only part of the series: what they hide is hidden for everyone, and counts and lists
  name only what they may see.
- **Clients.** The number and order of pages never change. The web asks for the list at every opening. The app does too, and a downloaded
  comic learns it at the next sync: the changes feed carries `hidden_pages_revision`, a page list `hidden_revision`, and a manifest
  with another number takes the list again (a dozen bytes when nothing changed; no Room migration: version 20 stays unused).
- **Place and percent.** The place saved is a page that is not hidden; the percent is counted among those, so the last of them is 100.
  Page labels keep the pages' own numbers, and "of N" ends at the last page there is to turn to.
- **Cost.** Per comic, the pass opens the file and reads its directory: about three jumps of a disk that turns for a CBZ or CB7 (30 ms at
  10 ms a jump), so 5,000 of them are about three minutes, once, beside whatever else runs. A RAR has no directory and costs a jump per
  page (about 2 s for 200 pages): 5,000 RARs are about three hours. The marks are at most nine rows a comic.

## Rejected
- A crop box from the server: it would be there only for pages that were scaled already, and not for books that are only on the phone.
- Timing on the server from the positions: it cannot tell reading from a book left open.
- Sending progress or reviews to other services; reading profiles by device and library; upscaling with a model.
