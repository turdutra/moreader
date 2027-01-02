# 0040: An ebook and its audiobook in step

Status: accepted (2027-01-01, the owner asked for it; details settled 2027-01-02).

## Context
Since ADR 0006 an ebook and its audiobook are one book with one rating, but two places: who listens on the way home has to look for the page in
the evening. It is the feature most asked for at Audiobookshelf that fits moreader (98 and 70 votes). Storyteller and BookOrbit solve it with an
aligner: a speech model gives the probable letters for every moment of the audio, and the text of the book is laid over them. It needs no
transcription, but a model, a lot of memory and minutes to hours of a processor: nothing for the server itself (ADR 0018: 31 MB idle).

**Licence.** `@storyteller/align` is MIT, but it works with `@storyteller/ghost-story`, which is **GPL-3.0** (npm, 2027-01-02). moreader is MIT.

## Decision
**One map, two levels.** What joins the two formats is a list of **anchors** in order: a moment of the audio (seconds on the whole book) and a place
in the text (`href`, `progression`). Between two anchors everything is estimated in proportion. Level 1 has an anchor for each chapter, level 2 one
for each sentence. The clients know one format and one rule.

### Level 1: chapters, by the server, for every pair
- For a book with an ebook (EPUB) and an audiobook that has chapters, the server pairs the chapters of both: by titles and numbers ("Chapter Twelve",
  "12", "XII", "Capítulo 12"), and by length, the share of the text against the share of the time. Both are in order; front matter, credits and an
  introduction on one side only are left out. It is pure code over the contents, the lengths of the text and the chapters, in `domain`.
- **Only when it is sound:** at least 5 chapters paired, at least 70% of the text and of the time covered, and a steady number of letters per
  second from chapter to chapter. Otherwise there is no map, and nothing is offered. Rather none than a wrong one.
- It is made when a book with both formats is opened, and kept (migration 0031) with the fingerprints of both files; a changed file or chapter
  list makes it anew.

### Level 2: sentences, by a worker, when an admin asks for it
- **`moreader-align` is a program of its own**, in `align/`, under **GPL-3.0-or-later** because of what it is made of. It talks to the server over HTTP only and is not
  part of the server, its image or the apps; those stay MIT. It is optional and off by default.
- **It asks for work; the server never calls it.** With `MOREADER_ALIGN_TOKEN` set, the worker takes a job, fetches the EPUB and the audio over the same
  HTTP, aligns, sends back the anchors and forgets the files. So it needs no access to the library, can run on a faster machine, and only needs the
  internet once per language, for the model.
- It sends **only times**: some tens of KB per book. No book is written, no audio copied into the library.
- An admin starts it in the book's gear ("Follow the voice…"), sees the progress, and can stop or remove it. One job at a time. A result that matches less than
  80% of the sentences is shown as doubtful and not used before the admin says so.

### Places
- The two formats keep a place each. Moving one never moves the other silently.
- Opening one format when the other was used later and is somewhere else offers "You listened on, to about here" / "You read on, to about here", with
  the words of the place, in the same bar that speaks of another device. With sentences the word "about" goes.
- The answer is remembered: declined once, it is not offered again until the other place moves.
- The map travels with a download: the offer works offline.
- "Another device is further" (ADR 0015) comes first; only one question at a time.

### Following the voice (level 2)
In the ebook reader, "Listen" plays the audiobook of the book from the page on screen. The sentence being spoken is marked and the page turns with it. Turning a page by
hand lets go of the voice until "Back to the voice". The player is the audiobook's own (speed, sleep timer, headset, notification).

## API (additions)
- `GET /api/v1/works/{id}/in-step` -> `{level, ebook_item_id, audio_item_id, anchors: [[seconds, chapter, progression]], chapters: [href], made_at}`, `404 no_map`. `ETag`.
- Admin: `POST`, `GET`, `DELETE /api/v1/works/{id}/alignment`.
- Worker, with the token: `POST /api/v1/align/jobs/next`, `GET /api/v1/align/jobs/{id}/files/{file_id}`, `PUT /api/v1/align/jobs/{id}/progress`, `PUT /api/v1/align/jobs/{id}/result`. Nothing else is
  open to it. Without the token in the environment these routes do not exist (404).
- `info.features.in_step`, and for admins whether a worker was seen in the last minutes.

## Order
First level 1 in server, web and app. Then the worker and "Listen" in the reader, as a pull request of its own.

## Rejected
- Whisper on the server or on the phone: slower and less exact than aligning a text that is known.
- EPUBs with audio inside (media overlays) as a result: a second copy of the audio, and a file in the library.
- The aligner inside moreader's image: gigabytes of memory, and its licence would become moreader's.
- Estimating over the whole book without chapters: an introduction or credits move everything by minutes.
