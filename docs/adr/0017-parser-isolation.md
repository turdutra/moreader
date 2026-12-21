# 0017: Parser isolation and resource limits

Status: accepted (2026-12-21)

## Context
Books come from the internet and are read by third-party parsers inside the server process.
`catch_panic` turns a panic into an error, but not a parser that allocates until the process is
killed, overflows its stack or never returns. The startup scan then met the same file after every
restart. And `lopdf` loads a whole PDF into memory to read its title (512 MiB for a 512 MiB file).

## Decision
- **One thread per parse, with a deadline** (`MOREADER_PARSE_TIMEOUT_SECS`, default 60). This
  covers the scan and the cover read at ingest. A panic is an error for that file, as before. A
  thread that misses the deadline is abandoned and the file is set aside.
- **A marker on disk.** Before a parse, `<config>/scan-guard/current` names the library and file;
  it is removed after. At startup, a marker that is still there names the file the process died
  on, and that is counted against its content (fingerprint). The **second** death on the same
  content sets it aside; a scan of the library that finishes forgets the counts (changed
  2026-12-21: one death used to be enough). A timeout is written down as its own record at once, so it survives if
  the abandoned parser later takes the process down. No `fsync`: the marker has to survive the
  process, not the machine.
- On `SIGTERM` or Ctrl+C the marker is removed and no new one is written, so a restart during a
  scan does not blame the file that happened to be read.
- **Quarantine** (`scan_quarantine`): scans, full ones too, skip the file and leave what the
  library knows of it untouched. The Inbox lists it ("crashed the scanner", "took too long to
  read") and `POST /api/v1/quarantine/{id}/retry` gives it another try. An entry whose file is
  gone is dropped.
- **Big PDFs** (`MOREADER_PDF_MAX_MB`, default 64) are not loaded. A small reader seeks from the
  end of the file (`startxref`, classic tables, cross-reference and object streams, incremental
  updates) to the catalog, page tree and Info dictionary, with every read, inflation, nesting and
  pointer chain bounded. When it cannot follow a file, the book keeps its file-name clues and is
  flagged "too large to inspect".

## Consequences and limits
- An abandoned thread cannot be stopped: it holds its memory and CPU until the process restarts.
  A file costs one such thread, once. If it takes the process down while another file is being
  read, that file is blamed too; an admin can retry it.
- A death that was not the file's fault (host out of memory, `docker kill`, memory pressure from
  page serving during a scan) is only counted. It takes two on the same content, with no finished
  scan in between, to set an innocent file aside.
- Two deaths of the process are possible per hostile file. A container memory limit
  (`mem_limit`, deployment hardening) is what keeps that death inside the container.
- Parsers that run outside a scan (reading comic pages from an archive) are not covered.

## Rejected
- **A child process per parse** (`moreader parse-file`) with `RLIMIT_AS` and a kill on timeout.
  It would contain memory bombs and loops completely. It needs a serialised form of every
  parser's result and covers, a second entry point, and `rlimit` calls outside safe Rust or a new
  dependency. The thread and the marker reach the goal that matters, no crash loop and no stuck
  scanner, with far less code. Revisit if a real file shows that is not enough.
- **A marker row in SQLite**: the parsers run on a blocking thread without the async database
  handle, and a database write per file costs more than a small file.
- **`mmap` for large PDFs**: the workspace forbids `unsafe`.
