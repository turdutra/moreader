# 0016: Incremental scans; covers are read when needed

Status: accepted (2026-12-21)

Extends ADR 0004. Identity stays content-first: this only changes *when a file is read again*.

## Context
Every scan (at startup and every 6 hours) opened, fingerprinted and parsed every file, and the
scan report carried the embedded cover of every item until ingest had run: peak memory grew with
the sum of all covers (measured: 517 MiB for 500 books with 1 MiB covers), and the whole library
was read from disk four times a day.

## Decision
- `item_files` stores what the file system said when the file was last read: `size`, `mtime_ns`
  and `inode`. A file at a known path for which all three are unchanged is not opened. It is
  reported as *unchanged* and takes part in ingest like any other (so it is not marked missing).
- The inode catches what size and time do not: a file replaced by a tool that preserves times
  (`rsync`, `cp -p` onto a temporary file, then rename) and two files that swapped names.
- Everything else takes the full path: a new path (so moves and renames are still found by
  fingerprint), a changed stat, a missing row that is back, a row without stored stat (all rows
  from before migration 0010, once).
- Grouping audio files needs the tags of all of them, so the audio files of one book folder (or
  set of disc folders) are skipped together or not at all. One new, changed or removed file means
  the folder's tags are read again; the fingerprints of the unchanged files are still reused.
- A folder of images is stored as one file: its size is the sum of the images, its time the newest
  of the folder, the images and `ComicInfo.xml`.
- Stats are recorded only after an item was stored, so a failed write is read again.
- A full scan can be forced: `POST /api/v1/libraries/{id}/scan?full=true`, or
  `MOREADER_FULL_RESCAN=1` for the startup scan.
- The scan report never holds cover bytes, only where a cover is (file and kind). Ingest reads one
  cover at a time, for a new item, for a work that has none, or for an edited file whose work's
  cover came from a file (`embedded` or `companion`, and not locked).

## Consequences
- A rescan of an unchanged library is a directory walk plus one `stat` per file.
- Not noticed until a full scan: content changed with size, time and inode all kept; a
  `cover.jpg`, `metadata.opf` or `desc.txt` added next to a book that is already in the library
  (before this, a new one was not applied to an existing work either, except through a re-ingest
  of a lost cover).
- A new version of a parser does not re-read old files by itself. It did not update the metadata
  of existing works before, so only durations, track numbers and missing covers are affected; run
  a full scan if a release says so.
- Files the library does not keep (a plain `.zip` that is not a comic) have no row, so they are
  looked at on every scan.
- A new file is opened twice for its cover (the scan learns that there is one, ingest reads it). Of a
  comic the scan reads the directory and `ComicInfo.xml` only: which page is the cover is known from
  those, and the checksums of its first and last pages are noted at the same time (ADR 0039, 13).
- The report still holds the metadata of every item that was *read* (about 1.6 KB per item in a
  test library), so a first scan grows with the number of books, not with their size.

## Rejected
- Streaming the report to ingest folder by folder: move detection needs all of one scan's files
  at once, and references bound the memory without changing ingest's bookkeeping.
- Comparing modification times only, or adding `ctime`: the first misses preserved times, the
  second re-reads the library after any permission or ownership change.
- A periodic automatic full scan: a button and a switch are enough until a case shows otherwise.
