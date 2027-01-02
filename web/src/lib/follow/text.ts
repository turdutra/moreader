// A place in a chapter as the server counts it (ADR 0040, level 2): code points of the text of
// `<body>`, each text node's runs of white space collapsed to one space, blank texts between blocks
// left out, `script` and `style` silent. The same rules as the server's `domain::xpointer::Chapter`.
// Pure: it reads any tree with DOM-like nodes.

export interface TreeNode {
	readonly nodeType: number;
	readonly localName?: string | null;
	readonly childNodes: ArrayLike<TreeNode>;
	/** Of text and CDATA nodes. */
	readonly data?: string;
}

const ELEMENT = 1;
const TEXT = 3;
const CDATA = 4;

/** Elements whose white space is kept. */
const PRESERVE = new Set(['pre', 'code', 'listing', 'plaintext', 'xmp', 'textarea']);
/** Elements that flow within a line: a blank text between two of them counts. */
const INLINE = new Set(
	(
		'a abbr acronym b bdi bdo big br cite code data del dfn em font i img ins kbd mark q ruby s ' +
		'samp small span strong sub sup time tt u var wbr'
	).split(' ')
);

const SPACE = /^[\t\n\f\r ]$/;
const BLANK = /^[\t\n\f\r ]*$/;

/** A text node that is part of the chapter's text. */
export interface Piece<N> {
	node: N;
	/** Where it starts in the chapter, in code points. */
	start: number;
	/** For each of its code points, the offset in `node.data`. */
	units: number[];
}

export interface ChapterText<N> {
	/** One entry per code point. */
	chars: string[];
	pieces: Piece<N>[];
}

const isInline = (node: TreeNode) => INLINE.has(node.localName ?? '');

export function chapterText<N extends TreeNode>(body: N): ChapterText<N> {
	const chars: string[] = [];
	const pieces: Piece<N>[] = [];
	// A stack, not recursion: a hostile book can nest very deep.
	const stack: { element: TreeNode; children: TreeNode[]; at: number; preserve: boolean }[] = [];
	const enter = (element: TreeNode, preserve: boolean) => {
		const children = Array.from(element.childNodes).filter(
			(c) => c.nodeType === ELEMENT || c.nodeType === TEXT || c.nodeType === CDATA
		);
		stack.push({ element, children, at: 0, preserve });
	};
	enter(body, false);
	while (stack.length > 0) {
		const top = stack[stack.length - 1];
		const child = top.children[top.at++];
		if (!child) {
			stack.pop();
			continue;
		}
		if (child.nodeType === ELEMENT) {
			const name = child.localName ?? '';
			if (name === 'script' || name === 'style') continue;
			enter(child, top.preserve || PRESERVE.has(name));
			continue;
		}
		const data = child.data ?? '';
		if (!top.preserve && BLANK.test(data)) {
			const block = (n: TreeNode | undefined) =>
				n !== undefined && n.nodeType === ELEMENT && !isInline(n);
			const at = top.at - 1;
			const kept =
				isInline(top.element) ||
				(at > 0 && !block(top.children[at - 1]) && !block(top.children[at + 1]));
			if (!kept) continue;
		}
		const piece: Piece<N> = { node: child as N, start: chars.length, units: [] };
		let space = false;
		let unit = 0;
		for (const c of data) {
			if (!top.preserve && SPACE.test(c)) {
				if (!space) {
					chars.push(' ');
					piece.units.push(unit);
				}
				space = true;
			} else {
				chars.push(c);
				piece.units.push(unit);
				space = false;
			}
			unit += c.length;
		}
		pieces.push(piece);
	}
	return { chars, pieces };
}

/** The piece holding the code point `offset` (the last one that starts at or before it). */
function pieceAt<N>(text: ChapterText<N>, offset: number): Piece<N> | null {
	let low = 0;
	let high = text.pieces.length - 1;
	let found: Piece<N> | null = null;
	while (low <= high) {
		const middle = (low + high) >> 1;
		if (text.pieces[middle].start <= offset) {
			found = text.pieces[middle];
			low = middle + 1;
		} else high = middle - 1;
	}
	return found;
}

/** The DOM position of the code points `from` to `to` (not including `to`), for a `Range`. */
export function domSpan<N extends TreeNode>(
	text: ChapterText<N>,
	from: number,
	to: number
): { start: N; startOffset: number; end: N; endOffset: number } | null {
	const end = Math.min(to, text.chars.length);
	const first = pieceAt(text, from);
	const last = pieceAt(text, end - 1);
	if (from < 0 || from >= end || !first || !last) return null;
	const unit = last.units[end - 1 - last.start];
	return {
		start: first.node,
		startOffset: first.units[from - first.start],
		end: last.node,
		endOffset: unit + text.chars[end - 1].length
	};
}

/** The chapter offset of `unit` in the text node of `piece`. */
export function offsetIn<N>(piece: Piece<N>, unit: number): number {
	let count = 0;
	while (count < piece.units.length && piece.units[count] < unit) count += 1;
	return piece.start + count;
}

export interface SentenceRef {
	offset: number;
	length: number;
	/** White space collapsed to one space. */
	text: string;
}

export interface Span {
	from: number;
	to: number;
}

/** How far from the server's offset the words are looked for. */
export const SEARCH = 4000;
/** Words this short are everywhere: only near the offset. */
const SHORT = 12;
const SHORT_SEARCH = 200;

const squeeze = (s: string) => s.replace(/\s+/gu, '');

/**
 * Where the sentence is: at the server's offset when the words there are its own, else where they
 * are nearest to it (white space ignored). Null when they are not found: then nothing is marked.
 */
export function locateSentence<N>(text: ChapterText<N>, sentence: SentenceRef): Span | null {
	const wanted = squeeze(sentence.text);
	if (wanted === '') return null;
	const { offset, length } = sentence;
	const there = text.chars.slice(offset, offset + length).join('');
	if (squeeze(there) === wanted) return { from: offset, to: offset + length };

	const window = Array.from(wanted).length < SHORT ? SHORT_SEARCH : SEARCH;
	const low = Math.max(0, offset - window);
	const high = Math.min(text.chars.length, offset + length + window);
	let hay = '';
	// For every UTF-16 unit of `hay`, the code point it came from.
	const at: number[] = [];
	for (let i = low; i < high; i += 1) {
		const c = text.chars[i];
		if (/\s/u.test(c)) continue;
		for (let u = 0; u < c.length; u += 1) at.push(i);
		hay += c;
	}
	let best: Span | null = null;
	for (let found = hay.indexOf(wanted); found >= 0; found = hay.indexOf(wanted, found + 1)) {
		const span = { from: at[found], to: at[found + wanted.length - 1] + 1 };
		if (!best || Math.abs(span.from - offset) < Math.abs(best.from - offset)) best = span;
	}
	return best;
}
