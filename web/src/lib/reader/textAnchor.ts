// Finding a quoted passage again in the text of a page (a highlight's `text.before/highlight/after`,
// which other clients write too) and quoting one. Pure: the text is a list of strings, one per
// DOM text node, and places are (index in that list, offset in that string).
//
// Matching ignores white space altogether: clients differ in how they join paragraphs and lines.

export interface Span {
	startIndex: number;
	startOffset: number;
	endIndex: number;
	/** Exclusive. */
	endOffset: number;
}

export interface TextQuote {
	before: string;
	highlight: string;
	after: string;
}

/** Characters of context kept on each side of a highlight. */
export const CONTEXT_CHARS = 40;

const collapse = (s: string) => s.replace(/\s+/g, ' ');

function joined(strs: readonly string[], index: number, offset: number): number {
	let sum = 0;
	for (let i = 0; i < index; i += 1) sum += strs[i].length;
	return sum + offset;
}

/** The quoted text of a span with its context, and where the span starts (0 to 1). */
export function quoteOf(
	strs: readonly string[],
	span: Span,
	context = CONTEXT_CHARS
): TextQuote & { progression: number } {
	const all = strs.join('');
	const start = joined(strs, span.startIndex, span.startOffset);
	const end = joined(strs, span.endIndex, span.endOffset);
	return {
		before: collapse(all.slice(Math.max(0, start - context * 2), start)).slice(-context),
		highlight: collapse(all.slice(start, end)).trim(),
		after: collapse(all.slice(end, end + context * 2)).slice(0, context),
		progression: all.length > 0 ? start / all.length : 0
	};
}

/** The text without white space, and for each of its characters where it came from. */
function squeeze(strs: readonly string[]) {
	let text = '';
	const at: [number, number][] = [];
	strs.forEach((s, index) => {
		for (let offset = 0; offset < s.length; offset += 1) {
			if (/\s/.test(s[offset])) continue;
			text += s[offset];
			at.push([index, offset]);
		}
	});
	return { text, at };
}

const strip = (s: string | undefined) => (s ?? '').replace(/\s+/g, '');

function sharedSuffix(a: string, b: string): number {
	let n = 0;
	while (n < a.length && n < b.length && a[a.length - 1 - n] === b[b.length - 1 - n]) n += 1;
	return n;
}

function sharedPrefix(a: string, b: string): number {
	let n = 0;
	while (n < a.length && n < b.length && a[n] === b[n]) n += 1;
	return n;
}

/**
 * The span of `quote.highlight`: of the places where it occurs, the one whose context fits best,
 * then the one nearest to `progression`. Null when the text is not there.
 */
export function findQuote(
	strs: readonly string[],
	quote: Partial<TextQuote>,
	progression?: number
): Span | null {
	const needle = strip(quote.highlight);
	if (needle === '') return null;
	const { text, at } = squeeze(strs);
	const before = strip(quote.before);
	const after = strip(quote.after);
	const wanted = progression === undefined ? 0 : progression * text.length;
	let best: { index: number; score: number; off: number } | null = null;
	for (let i = text.indexOf(needle); i !== -1; i = text.indexOf(needle, i + 1)) {
		const score =
			sharedSuffix(text.slice(Math.max(0, i - before.length), i), before) +
			sharedPrefix(text.slice(i + needle.length, i + needle.length + after.length), after);
		const off = Math.abs(i - wanted);
		if (!best || score > best.score || (score === best.score && off < best.off)) {
			best = { index: i, score, off };
		}
	}
	if (!best) return null;
	const [startIndex, startOffset] = at[best.index];
	const [endIndex, endOffset] = at[best.index + needle.length - 1];
	return { startIndex, startOffset, endIndex, endOffset: endOffset + 1 };
}

/** Do two pieces of text say the same, white space aside? */
export function sameText(a: string, b: string): boolean {
	return strip(a) === strip(b);
}
