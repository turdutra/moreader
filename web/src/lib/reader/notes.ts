// Footnotes and endnotes in a book: is this link a reference to a note, and what does the note say?
//
// Only the words are taken: a note is shown in a popup of the app, outside the book's sandboxed
// frame, and book markup does not belong there (ADR 0009). Works on the parsed chapter, shown or not.
//
// assets/reader/notes.js of the Android reader is the same code without types; notes.test.ts runs
// its cases on both.

export interface BookNote {
	/** The note, one line per paragraph. */
	text: string;
	/** The page does not show it (`epubCss` hides footnotes): there is no place to go to. */
	hidden: boolean;
}

const REFERENCE = ['noteref', 'doc-noteref'];
const NOTE = ['footnote', 'endnote', 'rearnote', 'note', 'doc-footnote', 'doc-endnote'];
const BACK = ['backlink', 'doc-backlink', 'referrer'];
const HEADING = ['h1', 'h2', 'h3', 'h4', 'h5', 'h6'];
const INLINE = ['a', 'span', 'sup', 'sub', 'em', 'strong', 'i', 'b', 'small', 'big', 'font'];
const CONTAINER = ['body', 'div', 'section', 'article'];
const BLOCK = [
	...HEADING,
	...CONTAINER,
	...['address', 'aside', 'blockquote', 'dd', 'dl', 'dt', 'figcaption', 'figure', 'footer'],
	...['header', 'hr', 'li', 'ol', 'p', 'pre', 'table', 'tr', 'ul']
];
const SILENT = ['script', 'style', 'template', 'head'];

/** "[3]", "(3)" or a sign: a reference even when it is not raised. */
const SIGN = /^(\[\d{1,4}\]|\(\d{1,4}\)|[*†‡§¶]{1,4})$/u;
/** A link of only these leads back to the text. */
const ARROWS = /^(?:[\s↩↑⤴⬆←^[\]]|\uFE0E|\uFE0F)+$/u;
/** Longer than this it is only a note if the book says so. */
const MAX_GUESSED = 1500;
const MAX_NOTE = 8000;

function kinds(el: Element): string[] {
	const said = `${el.getAttribute('epub:type') ?? ''} ${el.getAttribute('role') ?? ''}`;
	return said.toLowerCase().split(/\s+/);
}

const isKind = (el: Element, wanted: string[]) => kinds(el).some((k) => wanted.includes(k));

const words = (el: Element) => (el.textContent ?? '').replace(/\s+/g, ' ').trim();

/** A short, raised link ("text¹"), or one that is written like a reference. */
function looksLikeReference(a: Element): boolean {
	const label = words(a);
	if (label === '' || label.length > 6) return false;
	if (SIGN.test(label)) return true;
	for (let el: Element | null = a; el && INLINE.includes(el.localName); el = el.parentElement) {
		if (el.localName === 'sup') return true;
	}
	const inside = Array.from(a.children);
	return inside.length === 1 && inside[0].localName === 'sup' && words(inside[0]) === label;
}

/** The note around the target, when the book marks it as one. */
function markedNote(target: Element): Element | null {
	for (let el: Element | null = target; el; el = el.parentElement) {
		if (isKind(el, NOTE)) return el;
	}
	return null;
}

/** The paragraph (list item, section) the target is in, or that it stands in front of. */
function blockOf(target: Element): Element {
	let el = target;
	while (INLINE.includes(el.localName) && el.parentElement) {
		const next = el.nextElementSibling;
		if (
			next &&
			words(el) === '' &&
			CONTAINER.includes(el.parentElement.localName) &&
			!INLINE.includes(next.localName)
		) {
			return next;
		}
		el = el.parentElement;
	}
	return el;
}

function read(node: Node, out: string[]): void {
	if (node.nodeType === 3 || node.nodeType === 4) {
		out.push((node as Text).data.replace(/\s+/g, ' '));
		return;
	}
	if (node.nodeType !== 1) return;
	const el = node as Element;
	const name = el.localName;
	if (SILENT.includes(name) || isKind(el, BACK)) return;
	if (name === 'a' && ARROWS.test(el.textContent ?? '')) return;
	const breaks = name === 'br' || BLOCK.includes(name);
	if (breaks) out.push('\n');
	for (const child of Array.from(el.childNodes)) read(child, out);
	if (breaks) out.push('\n');
}

function textOf(el: Element): string {
	const out: string[] = [];
	read(el, out);
	return out
		.join('')
		.split('\n')
		.map((line) => line.replace(/\s+/g, ' ').trim())
		.filter((line) => line !== '')
		.join('\n');
}

/** Something to read, not only the number of the note. */
const says = (text: string) => /\p{L}{2}/u.test(text);

/**
 * The note behind the link `a`, or null when it leads somewhere else (a chapter, back to the text).
 * `target` is what the link points at; `after` says that it comes later in the book than the link,
 * as notes do: without marks from the book, a link backwards is a way back.
 */
export function noteBehind(a: Element, target: Element, after: boolean): BookNote | null {
	if (isKind(a, BACK)) return null;
	const marked = markedNote(target);
	const sure = marked !== null || isKind(a, REFERENCE);
	if (!sure && !(after && looksLikeReference(a))) return null;
	const block = marked ?? blockOf(target);
	if (!sure && HEADING.includes(block.localName)) return null;
	let text = textOf(block);
	// The number alone in its paragraph: the note is in the next one.
	if (!says(text) && !marked && block.nextElementSibling) {
		text = [text, textOf(block.nextElementSibling)].filter((t) => t !== '').join('\n');
	}
	if (text === '') return null;
	const hidden = block.localName === 'aside' && isKind(block, ['footnote']);
	if (!hidden && (!says(text) || text.length > (sure ? MAX_NOTE : MAX_GUESSED))) return null;
	return { text, hidden };
}
