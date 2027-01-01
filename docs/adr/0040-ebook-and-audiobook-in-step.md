# 0040: An ebook and its audiobook in step

Status: accepted in outline (2027-01-01; the owner asked for it). Built last; details are settled here before it starts.

## Context
Since ADR 0006 an ebook and its audiobook are one book with one rating, but two places: who listens on the way home has to look for the page in
the evening. It is the feature most asked for at Audiobookshelf that fits moreader (98 and 70 votes). Storyteller and BookOrbit solve it with an
aligner: a speech model gives the probable letters for every moment of the audio, and the text of the book is laid over them. It needs no
transcription, but a model, a lot of memory and minutes to hours of a processor: nothing for the server itself (ADR 0018: 31 MB idle).

## Decision
**Two levels; the first needs nothing extra.**

1. **Chapters.** The server pairs the chapters of the audiobook with those of the ebook: by their titles and numbers, and by length (the share of
   the text against the share of the time), in order. Inside a chapter it estimates. It offers "Continue at about here" in the other format, always
   as an offer and with the word "about", and only when the pairing is sound (enough chapters paired, a steady number of letters per second).
2. **Sentences, optional.** A second container, `moreader-align`, off by default, aligns the pair with `@storyteller/align` (MIT) and sends back
   **only the times**: for each sentence its chapter, its place in the text and its moment. Some tens of KB per book, in the database. It reads the library
   read-only, writes no book, has no way to the internet but for the model, and runs one job at a time. An admin starts it per book, from the
   gear. With times, the place moves in both formats, and the reader can follow the voice: the sentence that is spoken is highlighted and the page turns.

**Places.** The two formats keep a place each. Moving one never moves the other silently: the other one offers "Continue where you stopped listening", as it does for
another device.

**The times belong to the two files** (their fingerprints). When one changes, they are dropped and level 1 takes over.

## Rejected
- Whisper on the server or on the phone: slower and less exact than aligning a text that is known.
- EPUBs with audio inside (media overlays) as a result: a second copy of the audio, and a file in the library.
