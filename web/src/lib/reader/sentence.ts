// The sentence a looked-up word stands in (ADR 0039 slice 7). Pure.

/** The most a kept sentence holds. */
export const MAX_SENTENCE = 1000;

const squash = (s: string) => s.replace(/\s+/g, ' ');

/** `text` cut to [`MAX_SENTENCE`] characters around `[start, end)`. */
function around(text: string, start: number, end: number): string {
	if (text.length <= MAX_SENTENCE) return text;
	const room = Math.max(0, MAX_SENTENCE - (end - start));
	const from = Math.max(0, Math.min(start - Math.floor(room / 2), text.length - MAX_SENTENCE));
	let cut = text.slice(from, from + MAX_SENTENCE);
	// Whole words at the cut ends.
	if (from > 0) cut = cut.replace(/^\S* /, '');
	if (from + MAX_SENTENCE < text.length) cut = cut.replace(/ \S*$/, '');
	return cut;
}

/**
 * The sentence (or sentences) around `selected` in a paragraph, given the text before and after it.
 * White space counts as one space: a line break in the markup does not end a sentence.
 */
export function sentenceAround(
	before: string,
	selected: string,
	after: string,
	language?: string | null
): string {
	const head = squash(before);
	const word = squash(selected);
	const text = head + word + squash(after);
	const start = head.length;
	const end = start + word.length;
	let from = 0;
	let to = text.length;
	let segmenter: Intl.Segmenter;
	try {
		segmenter = new Intl.Segmenter(language ?? undefined, { granularity: 'sentence' });
	} catch {
		// not a language tag
		segmenter = new Intl.Segmenter(undefined, { granularity: 'sentence' });
	}
	for (const s of segmenter.segment(text)) {
		const last = s.index + s.segment.length;
		if (s.index <= start && start < last) from = s.index;
		if (s.index < end && end <= last) {
			to = last;
			break;
		}
	}
	return around(text.slice(from, to), start - from, end - from).trim();
}
