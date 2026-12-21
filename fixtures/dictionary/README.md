# Dictionary fixture

`en-sample.jsonl` is a tiny, hand-written file in the shape of the
[wiktextract](https://github.com/tatuylonen/wiktextract) JSON Lines that `moreader dict build`
reads: a few words, inflected forms, expressions, translations, one record of another language, a
redirect and a broken line. The definitions were written for this project; nothing is copied from
Wiktionary. The tests build a dictionary from it.
