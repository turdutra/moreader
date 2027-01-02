// Where an ebook's screen is, for timing and time left. foliate-js gives each screen's share of
// its chapter (the spine file); the book's share is that times the chapter's. Pure. The app's
// `data/reading/Screens.kt` does the same from what Readium gives.

/** One screen, in parts of the whole book (0 to 1). */
export interface Screen {
	from: number;
	to: number;
	chapterEnd: number;
	/** The chapter is more than this one screen: `to - from` is the size of a full screen. */
	full: boolean;
}

/**
 * `at`: where in the chapter the screen starts; `size`: its share of the chapter; `sections`: the
 * book's chapter starts with the end (1) last.
 */
export function screenOf(
	sections: number[],
	index: number,
	at: number | null,
	size: number | null
): Screen | null {
	const start = sections[index];
	const end = sections[index + 1];
	if (start === undefined || end === undefined || at === null || !size || !(size > 0)) return null;
	const span = end - start;
	if (!(span > 0)) return null;
	const from = start + Math.min(1, at) * span;
	return {
		from,
		to: Math.min(end, from + size * span),
		chapterEnd: end,
		full: size < 0.99
	};
}

/**
 * Screens left in the chapter and the book after this one. `typical` is the last full screen's
 * share of the book: a chapter of one screen says nothing about how much a screen holds.
 */
export function screensLeft(
	screen: Screen,
	typical: number | null
): { chapter: number | null; book: number | null } {
	const share = screen.full ? screen.to - screen.from : typical;
	if (!share || !(share > 0)) return { chapter: null, book: null };
	return {
		chapter: Math.max(0, Math.round((screen.chapterEnd - screen.to) / share)),
		book: Math.max(0, Math.round((1 - screen.to) / share))
	};
}

export function countWords(text: string): number {
	return text.split(/\s+/).filter(Boolean).length;
}
