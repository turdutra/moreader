// The EPUB engine: the ONLY module that imports foliate-js (src/vendor/foliate-js, see its README).
// The rest of the app talks to the small `EpubEngine` interface below, so the engine can be swapped
// (for example for the Readium ts-toolkit, ADR 0010) without touching the reader page.
//
// Security: book content is untrusted. Scripts must not run, and the page's CSP forbids them (ADR
// 0009). This module adds a second layer: script resources are refused and every chapter is
// stripped of <script>, <iframe>, event handlers and `javascript:` URLs before it is shown.
import { sessionEnded } from '../api/client';
import { t } from '../i18n/index.svelte';
import '../../vendor/foliate-js/view.js';
import { Overlayer } from '../../vendor/foliate-js/overlayer.js';
import type {
	FoliateBook,
	FoliateLocation,
	FoliateTocItem,
	View
} from '../../vendor/foliate-js/view.js';
import { annotationLocator, textOf } from '../annotations/list';
import { countWords, screenOf, type Screen } from '../reading/screens';
import { fromFoliate, type SearchUpdate } from '../search/results';
import { sentencesFromSsml } from '../speech/sentences';
import type { Sentence, SpeechSource } from '../speech/speaker';
import { rangeOfQuote, spanOfRange, textNodes, textsOf } from './domText';
import {
	chapterText,
	domSpan,
	locateSentence,
	offsetIn,
	type ChapterText,
	type SentenceRef,
	type Span
} from '../follow/text';
import { noteBehind, type BookNote } from './notes';
import { actionForKey, actionForTap, type PageAction } from './pageActions';
import type { Box } from './popover';
import { cleanBook } from './sanitize';
import {
	epubCss,
	marginGap,
	marginMaxInline,
	type FontFace,
	type ReaderSettings
} from './settings';
import { chapterLanguage } from './language';
import { pictureAt, tapOpensPicture, type Picture } from './pictures';
import { sentenceAround } from './sentence';
import { EPUB_TYPE, type Locator, type RestoreTarget } from './locator';
import { quoteOf, sameText } from './textAnchor';
import { isSwipe, noInput, userTurned } from './turn';

/** Words selected in the book. `rect` is in the coordinates of the element the book is shown in. */
export interface SelectionInfo {
	text: string;
	rect: Box;
	locator: Locator;
	/** The sentence around the words. */
	sentence?: string;
}

/** A highlight to draw. `color` is the name of a CSS custom property. */
export interface MarkSpec {
	id: string;
	locator: Locator;
	color: string;
}

export type ReaderCommand = 'escape' | 'search';

const FLASH_KEY = 'moreader:flash';
const SPEECH_KEY = 'moreader:speech';
const VOICE_KEY = 'moreader:voice';
const FLASH_MS = 2500;
const SELECTION_DELAY_MS = 150;

export interface TocItem {
	label: string;
	href: string;
	subitems?: TocItem[];
}

export interface BookInfo {
	title: string;
	toc: TocItem[];
	/** Right-to-left page progression. */
	rtl: boolean;
	/** A fixed-layout book: font size, margins and themes do not apply. */
	fixedLayout: boolean;
}

/** Where the reader is now. */
export interface Relocation {
	/** Position in the whole book, 0 to 1 (the end of the visible page). */
	fraction: number;
	/** The chapter file (`book.sections[i].id`). */
	href: string;
	sectionIndex: number;
	sectionCount: number;
	/** Position inside the chapter, 0 to 1 (null when the engine cannot tell). */
	progression: number | null;
	cfi: string | null;
	tocLabel: string | null;
	tocHref: string | null;
	/**
	 * The user turned the page with their own hand (a swipe, or scrolling), as opposed to layout,
	 * rotation, settings or a jump. Page turns through `next`/`prev` are known to the caller.
	 */
	turned?: boolean;
	/** The screen in parts of the book, when the chapter's layout says. */
	screen: Screen | null;
	/** Words in the text on screen, null when there is none to count. */
	words: number | null;
	scrolled: boolean;
}

/** A link to another place in the book that was pressed. Nothing has moved yet. */
export interface BookLink {
	href: string;
	/** Where the link is on screen. */
	rect: Box;
	/** The footnote or endnote behind it, or null when it leads somewhere else. */
	note: Promise<BookNote | null>;
	/** Give the link the focus, after its note was read. */
	focus(): void;
}

/** The name and MIME type the downloaded bytes are given (see `bookFileHint`). */
export interface FileHint {
	name: string;
	type: string;
}

export interface EpubEngine {
	/**
	 * Download the book and show it in `host`. Rejects with a readable `Error`. `hint` is the name
	 * and MIME type foliate-js sees (EPUB by default; MOBI, AZW3 and FB2 need theirs, ADR 0012).
	 */
	/** `language`: the work's, for a file that does not say. */
	open(
		url: string,
		host: HTMLElement,
		hint?: FileHint,
		language?: string | null
	): Promise<BookInfo>;
	/** Show the saved position (or the first page when there is none). */
	restore(target: RestoreTarget | null): Promise<void>;
	next(): Promise<void>;
	prev(): Promise<void>;
	goToHref(href: string): Promise<void>;
	goToFraction(fraction: number): Promise<void>;
	/** Apply layout and theme; `systemDark` resolves the `auto` theme. */
	apply(settings: ReaderSettings, systemDark: boolean, faces?: FontFace[]): void;
	/** A picture of the book was tapped (or chosen with the keyboard): show it large. */
	onPicture(listener: (picture: Picture, keyboard: boolean) => void): void;
	onRelocate(listener: (r: Relocation) => void): void;
	/** A key was pressed or the page was tapped (also inside the book's frame). */
	onAction(listener: (a: PageAction) => void): void;
	/** A link inside the book was pressed: the listener shows its note or goes there. */
	onLink(listener: (link: BookLink) => void): void;
	/** Escape or "find" pressed inside the book. */
	onCommand(listener: (c: ReaderCommand) => void): void;
	/** The selection changed (or moved); null when nothing is selected. */
	onSelection(listener: (s: SelectionInfo | null) => void): void;
	clearSelection(): void;
	/** A highlight was tapped. */
	onMarkClick(listener: (id: string, rect: Box) => void): void;
	/** The highlights of the book: drawn now and whenever their chapter is shown. */
	setMarks(marks: MarkSpec[]): void;
	/** The place the page on screen starts at, for a bookmark. */
	pagePosition(): Locator | null;
	/** Is this place on the page on screen? */
	onPage(locator: Locator): boolean;
	/** Go to a place and outline its text for a moment. */
	show(locator: Locator): Promise<void>;
	/** Search the whole book, chapter by chapter; every match is outlined. */
	search(query: string, signal: AbortSignal): AsyncGenerator<SearchUpdate>;
	clearSearch(): void;
	/** Read aloud from the page on screen (null for a fixed-layout book). */
	speech(): SpeechSource | null;
	/** The book's own language tag, or null. */
	language(): string | null;
	// --- following the voice (ADR 0040): offsets are code points as the server counts ---
	/** The chapter file on screen, null when it cannot be followed (a fixed layout). */
	followHref(): string | null;
	showChapter(href: string): Promise<void>;
	/** The part of the chapter on screen. */
	pageSpan(): Span | null;
	/** Mark a sentence as read aloud marks its own, and say where it is; null clears. */
	markSentence(sentence: SentenceRef | null): Span | null;
	/** Where a sentence is in the chapter on screen, without marking it. */
	locateText(sentence: SentenceRef): Span | null;
	revealText(offset: number): Promise<void>;
	/** The place of a code point, to save it. */
	placeOf(offset: number): Relocation | null;
	/**
	 * A tap in the middle of a page that is on a word: return true to keep it from showing or
	 * hiding the bars.
	 */
	onTextTap(listener: (offset: number) => boolean): void;
	destroy(): void;
}

function titleOf(book: FoliateBook): string {
	const t = book.metadata?.title;
	if (typeof t === 'string') return t;
	if (t && typeof t === 'object') return Object.values(t)[0] ?? '';
	return '';
}

function toToc(items: FoliateTocItem[] | undefined): TocItem[] {
	return (items ?? []).map((i) => ({
		label: (i.label ?? '').trim() || '—',
		href: i.href,
		subitems: i.subitems?.length ? toToc(i.subitems) : undefined
	}));
}

/** Not `instanceof`: the elements belong to the frames of the chapters. */
const isElement = (value: unknown): value is Element =>
	typeof value === 'object' && value !== null && (value as Node).nodeType === 1;

/** Only web links open outside the reader, and never with access to this page. */
function openExternal(href: string): void {
	try {
		const url = new URL(href);
		if (url.protocol === 'http:' || url.protocol === 'https:') {
			window.open(url.href, '_blank', 'noopener,noreferrer');
		}
	} catch {
		// not an address, or a place in the book: ignore
	}
}

/**
 * The target of a link that foliate does not see (an SVG's `xlink:href`, an image map): the browser
 * would load it in the chapter's own frame, where the page's policy leaves an empty one.
 */
function strayLink(target: Element | null): string | null {
	const link = target?.closest?.('a, area');
	if (!link || (link.localName === 'a' && link.hasAttribute('href'))) return null;
	return link.getAttribute('href') ?? link.getAttributeNS('http://www.w3.org/1999/xlink', 'href');
}

export function createEpubEngine(): EpubEngine {
	let view: View | null = null;
	let host: HTMLElement | null = null;
	let rtl = false;
	let fixed = false;
	const relocateListeners: ((r: Relocation) => void)[] = [];
	const actionListeners: ((a: PageAction) => void)[] = [];
	const emitAction = (a: PageAction) => actionListeners.forEach((l) => l(a));
	const commandListeners: ((c: ReaderCommand) => void)[] = [];
	const emitCommand = (c: ReaderCommand) => commandListeners.forEach((l) => l(c));
	const selectionListeners: ((s: SelectionInfo | null) => void)[] = [];
	const linkListeners: ((link: BookLink) => void)[] = [];
	const markListeners: ((id: string, rect: Box) => void)[] = [];
	const pictureListeners: ((picture: Picture, keyboard: boolean) => void)[] = [];
	const emitPicture = (p: Picture, keyboard: boolean) =>
		pictureListeners.forEach((l) => l(p, keyboard));
	/** The book's language, for chapters that do not say theirs. */
	let bookLanguage: (string | null | undefined)[] = [];
	let marks = new Map<string, MarkSpec>();
	/** What is drawn in each chapter's overlay, to take away what was deleted. */
	const drawn = new WeakMap<Overlayer, Set<string>>();
	let sectionIndex = 0;
	/** What the user's hands did, to tell their page turns from the engine's own moves. */
	const input = noInput();
	let touched: { x: number; y: number } | null = null;
	let lastPlace = '';
	let selectionTimer: ReturnType<typeof setTimeout> | undefined;
	let flashTimer: ReturnType<typeof setTimeout> | undefined;
	let searchRun = 0;
	/** The sentence of the voice, drawn again when its chapter is laid out anew. */
	let voiced: { index: number; sentence: SentenceRef } | null = null;
	/** The offsets of a page, found once: the range of a page is made anew with each relocation. */
	const pageSpans = new WeakMap<Range, Span>();
	let textTap: (offset: number) => boolean = () => false;
	const texts = new WeakMap<Document, ChapterText<Node>>();
	/** The reader was left: what is still on its way is dropped. */
	const left = new AbortController();

	const contents = () => view?.renderer?.getContents() ?? [];

	/** The value of a CSS custom property of the app (the overlays are SVG in our document). */
	const cssValue = (name: string) =>
		getComputedStyle(document.documentElement).getPropertyValue(name).trim() || 'currentColor';

	/** A range (or element) of the chapter's frame, in the coordinates of `host`. */
	function boxOf(doc: Document, range: Range | Element): Box {
		const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
		const outer = host?.getBoundingClientRect();
		const r = range.getBoundingClientRect();
		return {
			left: (frame?.left ?? 0) + r.left - (outer?.left ?? 0),
			top: (frame?.top ?? 0) + r.top - (outer?.top ?? 0),
			width: r.width,
			height: r.height
		};
	}

	const sectionHref = (index: number) => String(view?.book.sections[index]?.id ?? '');

	function sectionOf(locator: Locator): number | null {
		const v = view;
		if (!v) return null;
		const cfi = locator.locations?.cfi;
		if (cfi) {
			try {
				return v.resolveCFI(cfi).index;
			} catch {
				// a CFI another program wrote differently: use the chapter's name
			}
		}
		const index = v.book.sections.findIndex((s) => String(s.id) === locator.href);
		if (index >= 0) return index;
		return v.book.resolveHref(locator.href)?.index ?? null;
	}

	/** The text a locator points at in a shown chapter: by CFI, else by the quoted words. */
	function rangeIn(doc: Document, index: number, locator: Locator): Range | null {
		const quote = textOf({ locator });
		let fromCfi: Range | null = null;
		const cfi = locator.locations?.cfi;
		if (cfi && view) {
			try {
				const target = view.resolveCFI(cfi);
				const found = target.index === index ? target.anchor(doc) : null;
				if (found && typeof found === 'object' && 'startContainer' in found) fromCfi = found;
			} catch {
				// the file changed: the quote may still be there
			}
		}
		if (fromCfi && (!quote.highlight || sameText(fromCfi.toString(), quote.highlight))) {
			return fromCfi;
		}
		if (quote.highlight) {
			return rangeOfQuote(doc.body, quote, locator.locations?.progression);
		}
		return fromCfi;
	}

	/** The note behind a link, read from its chapter: shown now, or parsed for this. */
	async function noteOf(a: Element, href: string): Promise<BookNote | null> {
		const doc = a.ownerDocument;
		const from = contents().find((c) => c.doc === doc)?.index;
		const book = view?.book;
		if (!book || from === undefined) return null;
		try {
			const at = await book.resolveHref(href); // MOBI and AZW3 answer later
			if (!at || typeof at.anchor !== 'function') return null;
			const there = at.index === from ? doc : await book.sections[at.index]?.createDocument?.();
			const target: unknown = there && at.anchor(there);
			if (!isElement(target)) return null;
			const after =
				at.index === from
					? (a.compareDocumentPosition(target) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
					: at.index > from;
			return noteBehind(a, target, after);
		} catch (e) {
			console.warn('Cannot read the note of a link', e);
			return null;
		}
	}

	function textOfDoc(doc: Document): ChapterText<Node> {
		let found = texts.get(doc);
		if (!found) {
			found = chapterText<Node>(doc.body);
			texts.set(doc, found);
		}
		return found;
	}

	const shown = () => contents().find((c) => c.index === sectionIndex);

	function rangeOfText(doc: Document, from: number, to: number): Range | null {
		const span = domSpan(textOfDoc(doc), from, to);
		if (!span) return null;
		const range = doc.createRange();
		range.setStart(span.start, span.startOffset);
		range.setEnd(span.end, span.endOffset);
		return range;
	}

	/** The chapter offset of a DOM position. */
	function offsetOfPosition(doc: Document, container: Node, offset: number): number {
		const { pieces, chars } = textOfDoc(doc);
		const own = pieces.find((p) => p.node === container);
		if (own) return offsetIn(own, offset);
		// Between elements: the first counted text from there on.
		const child = container.childNodes[offset];
		const next = pieces.find((p) => {
			const where = (child ?? container).compareDocumentPosition(p.node);
			if (child && (child === p.node || child.contains(p.node))) return true;
			return (
				(where & Node.DOCUMENT_POSITION_FOLLOWING) !== 0 &&
				(child !== undefined || (where & Node.DOCUMENT_POSITION_CONTAINED_BY) === 0)
			);
		});
		return next ? next.start : chars.length;
	}

	function drawVoice(): Span | null {
		let found: Span | null = null;
		for (const { doc, index, overlayer } of contents()) {
			overlayer?.remove(VOICE_KEY);
			if (!voiced || voiced.index !== index) continue;
			found = locateSentence(textOfDoc(doc), voiced.sentence);
			const range = found && rangeOfText(doc, found.from, found.to);
			if (range) {
				overlayer?.add(VOICE_KEY, range, Overlayer.highlight, { color: cssValue('--accent') });
			}
		}
		return found;
	}

	/** The code point under a tap, null when the tap is on no character. */
	function offsetAtPoint(doc: Document, x: number, y: number): number | null {
		const caret = doc.caretPositionFromPoint?.(x, y);
		const legacy = caret ? null : doc.caretRangeFromPoint?.(x, y);
		const node = caret?.offsetNode ?? legacy?.startContainer;
		const at = caret?.offset ?? legacy?.startOffset ?? 0;
		if (!node || node.nodeType !== 3) return null;
		// The caret is the nearest one: is the tap really on a letter next to it?
		const length = node.nodeValue?.length ?? 0;
		for (const from of [at, at - 1]) {
			if (from < 0 || from >= length) continue;
			const range = doc.createRange();
			range.setStart(node, from);
			range.setEnd(node, from + 1);
			const hit = [...range.getClientRects()].some(
				(r) => x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
			);
			if (hit) return offsetOfPosition(doc, node, from);
		}
		return null;
	}

	function drawMarks(): void {
		for (const { doc, index, overlayer } of contents()) {
			if (!overlayer) continue;
			for (const id of drawn.get(overlayer) ?? []) if (!marks.has(id)) overlayer.remove(id);
			const now = new Set<string>();
			for (const mark of marks.values()) {
				if (sectionOf(mark.locator) !== index) continue;
				const range = rangeIn(doc, index, mark.locator);
				if (!range) continue;
				overlayer.add(mark.id, range, Overlayer.highlight, { color: cssValue(mark.color) });
				now.add(mark.id);
			}
			drawn.set(overlayer, now);
		}
	}

	/** Where a range is in the chapter and the book, with the words around it. */
	function describe(doc: Document, index: number, range: Range) {
		const nodes = textNodes(doc.body);
		const span = spanOfRange(nodes, range);
		if (!span || !view) return null;
		const quote = quoteOf(textsOf(nodes), span);
		const fractions = view.getSectionFractions();
		const start = fractions[index] ?? 0;
		const end = fractions[index + 1] ?? 1;
		let title: string | null = null;
		try {
			title = view.getProgressOf(index, range).tocItem?.label?.trim() || null;
		} catch {
			// no table of contents
		}
		return {
			quote,
			position: {
				href: sectionHref(index),
				type: EPUB_TYPE,
				title,
				progression: quote.progression,
				totalProgression: start + quote.progression * Math.max(0, end - start)
			}
		};
	}

	/** The sentence of the paragraph the words are in. */
	function sentenceOf(doc: Document, range: Range, selected: string): string {
		const node = range.startContainer;
		const parent = isElement(node) ? node : node.parentElement;
		const block =
			parent?.closest(
				'p, li, dd, dt, blockquote, td, th, figcaption, h1, h2, h3, h4, h5, h6, pre'
			) ?? parent?.closest('div, section, body');
		if (!block) return sentenceAround('', selected, '', doc.documentElement.lang);
		const before = doc.createRange();
		before.setStart(block, 0);
		before.setEnd(range.startContainer, range.startOffset);
		const after = doc.createRange();
		// A selection that runs into the next paragraph has nothing after it.
		after.selectNodeContents(block);
		if (block.contains(range.endContainer)) after.setStart(range.endContainer, range.endOffset);
		else after.collapse(false);
		return sentenceAround(
			before.toString(),
			range.toString(),
			after.toString(),
			doc.documentElement.lang
		);
	}

	/** Pictures can be reached and opened with the keyboard and a screen reader. */
	function markPictures(doc: Document): void {
		for (const el of doc.querySelectorAll('img, svg')) {
			const picture = pictureAt(el);
			if (!picture || el.hasAttribute('tabindex')) continue;
			el.setAttribute('tabindex', '0');
			el.setAttribute('role', 'button');
			el.setAttribute('data-moreader-picture', '');
			el.setAttribute(
				'aria-label',
				picture.alt ? `${t('reader.pictureOpen')}: ${picture.alt}` : t('reader.pictureOpen')
			);
		}
	}

	function selectionIn(doc: Document, index: number): SelectionInfo | null {
		const selection = doc.defaultView?.getSelection();
		if (!view || !selection || selection.isCollapsed || selection.rangeCount === 0) return null;
		const range = selection.getRangeAt(0).cloneRange();
		const text = range.toString().replace(/\s+/g, ' ').trim();
		if (!text) return null;
		const described = describe(doc, index, range);
		if (!described) return null;
		const { before, highlight, after } = described.quote;
		return {
			text,
			sentence: sentenceOf(doc, range, text),
			rect: boxOf(doc, range),
			locator: annotationLocator(
				{ ...described.position, cfi: view.getCFI(index, range) },
				{ before, highlight, after }
			)
		};
	}

	function emitSelection(): void {
		let found: SelectionInfo | null = null;
		for (const { doc, index } of contents()) found ??= selectionIn(doc, index);
		selectionListeners.forEach((l) => l(found));
	}

	/** Watch touches and scrolling, in the book's frames and on the engine's own scroller. */
	function watchInput(target: EventTarget): void {
		const options = { passive: true, capture: true };
		const point = (e: Event) => {
			const t = (e as TouchEvent).changedTouches[0];
			return { x: t.screenX, y: t.screenY };
		};
		target.addEventListener('touchstart', (e) => (touched = point(e)), options);
		target.addEventListener(
			'touchmove',
			(e) => {
				input.scrolledAt = Date.now();
				if (touched && isSwipe(touched, point(e))) input.swipedAt = Date.now();
			},
			options
		);
		target.addEventListener(
			'touchend',
			(e) => {
				if (touched && isSwipe(touched, point(e))) input.swipedAt = Date.now();
				touched = null;
			},
			options
		);
		target.addEventListener('wheel', () => (input.scrolledAt = Date.now()), options);
	}

	function onSectionLoaded(doc: Document): void {
		watchInput(doc);
		// Hyphenation and sentence borders need the chapter's language.
		const root = doc.documentElement;
		const language = chapterLanguage(
			root.getAttribute('lang'),
			root.getAttribute('xml:lang'),
			bookLanguage
		);
		if (language && root.getAttribute('lang') !== language) root.setAttribute('lang', language);
		// Once the pictures have their size.
		setTimeout(() => markPictures(doc), 250);
		// Was something selected or a highlight's editor open when the tap began?
		let hadSelection = false;
		doc.addEventListener('keydown', (e) => {
			if (e.key === 'Escape') return emitCommand('escape');
			if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
				e.preventDefault();
				return emitCommand('search');
			}
			const focused = e.target as Element | null;
			if (
				(e.key === 'Enter' || e.key === ' ') &&
				focused?.hasAttribute?.('data-moreader-picture')
			) {
				const picture = pictureAt(focused);
				if (picture) {
					e.preventDefault();
					return emitPicture(picture, true);
				}
			}
			// Shift + arrows extend the selection; other shortcuts belong to the browser.
			if (e.ctrlKey || e.metaKey || e.altKey || (e.shiftKey && e.key !== ' ')) return;
			const a = actionForKey(e.key, rtl);
			if (a) {
				e.preventDefault();
				emitAction(a);
			}
		});
		doc.addEventListener('selectionchange', () => {
			clearTimeout(selectionTimer);
			selectionTimer = setTimeout(emitSelection, SELECTION_DELAY_MS);
		});
		doc.addEventListener('pointerdown', () => {
			hadSelection = !!doc.defaultView?.getSelection()?.toString();
		});
		doc.addEventListener('click', (e) => {
			// Links are handled by foliate; a text selection must not turn the page.
			if ((e.target as Element | null)?.closest?.('a[href]')) return;
			const stray = strayLink(e.target as Element | null);
			if (stray !== null) {
				e.preventDefault();
				return openExternal(stray);
			}
			if (hadSelection || doc.defaultView?.getSelection()?.toString()) return;
			const [key, range] =
				contents()
					.find((c) => c.doc === doc)
					?.overlayer?.hitTest({ x: e.clientX, y: e.clientY }) ?? [];
			if (key && range && marks.has(key)) {
				const box = boxOf(doc, range);
				return markListeners.forEach((l) => l(key, box));
			}
			const frame = doc.defaultView?.frameElement;
			if (!frame || !host) return;
			const x = frame.getBoundingClientRect().left + e.clientX - host.getBoundingClientRect().left;
			const width = host.getBoundingClientRect().width;
			const action = actionForTap(x, width, rtl);
			const picture = pictureAt(e.target as Element | null);
			if (picture) {
				const size = picture.element.getBoundingClientRect();
				if (tapOpensPicture(action, size, width)) return emitPicture(picture, false);
			}
			if (action === 'toggle-chrome') {
				const offset = offsetAtPoint(doc, e.clientX, e.clientY);
				if (offset !== null && textTap(offset)) return;
			}
			emitAction(action);
		});
	}

	// --- read aloud ---

	function speakRange(range: Range): void {
		const content = contents().find((c) => c.doc === range.startContainer.ownerDocument);
		if (!content?.overlayer || !view) return;
		content.overlayer.add(SPEECH_KEY, range, Overlayer.highlight, { color: cssValue('--accent') });
		void view.renderer.scrollToAnchor(range);
	}

	/** foliate splits sentences with `Intl.Segmenter`, which needs a language it accepts. */
	function ensureLanguage(doc: Document): void {
		try {
			if (Intl.getCanonicalLocales(doc.documentElement.lang).length > 0) return;
		} catch {
			// not a language tag
		}
		doc.documentElement.lang = view?.language.canonical ?? 'en';
	}

	function sentences(ssml: string | undefined): Sentence[] {
		const tts = view?.tts;
		if (!ssml || !tts) return [];
		return sentencesFromSsml(ssml).map(({ mark, text }) => ({
			text,
			show: () => {
				if (mark !== null) tts.setMark(mark);
			}
		}));
	}

	async function firstSentences(): Promise<Sentence[] | null> {
		const v = view;
		const content = contents()[0];
		if (!v || !content) return null;
		ensureLanguage(content.doc);
		await v.initTTS('sentence', speakRange);
		const tts = v.tts;
		if (!tts) return null;
		const visible = v.lastLocation?.range;
		let ssml: string | undefined;
		try {
			ssml =
				visible?.startContainer.ownerDocument === content.doc ? tts.from(visible) : tts.start();
		} catch {
			ssml = tts.start(); // nothing starts after the top of the page: the chapter's start
		}
		const found = sentences(ssml);
		return found.length > 0 ? found : nextSentences();
	}

	async function nextSentences(): Promise<Sentence[] | null> {
		for (;;) {
			const v = view;
			const content = contents()[0];
			if (!v?.tts || !content) return null;
			// The reader went to another chapter meanwhile: go on from what is on screen.
			if (v.tts.doc !== content.doc) return firstSentences();
			let ssml = v.tts.next();
			if (!ssml) {
				await v.renderer.nextSection();
				const after = contents()[0];
				if (!after || after.index === content.index) return null; // the end of the book
				ensureLanguage(after.doc);
				await v.initTTS('sentence', speakRange);
				ssml = v.tts?.start();
			}
			const found = sentences(ssml);
			if (found.length > 0) return found;
		}
	}

	const speechSource: SpeechSource = {
		first: firstSentences,
		next: nextSentences,
		clear: () => {
			for (const { overlayer } of contents()) overlayer?.remove(SPEECH_KEY);
		}
	};

	function relocation(
		v: View,
		sectionFraction: number | undefined,
		loc: FoliateLocation,
		screenSize: number | undefined
	): Relocation {
		const index = loc.section.current;
		const renderer = v.renderer;
		const size =
			screenSize ?? (renderer.size && renderer.viewSize ? renderer.size / renderer.viewSize : null);
		const text = loc.range?.toString();
		return {
			fraction: loc.fraction,
			// MOBI and FB2 sections are numbered (their `id` is a number): the locator wants text.
			href: String(v.book.sections[index]?.id ?? ''),
			sectionIndex: index,
			sectionCount: loc.section.total,
			progression:
				typeof sectionFraction === 'number' && Number.isFinite(sectionFraction)
					? Math.min(1, Math.max(0, sectionFraction))
					: null,
			cfi: loc.cfi ?? null,
			tocLabel: loc.tocItem?.label ?? null,
			tocHref: loc.tocItem?.href ?? null,
			screen: screenOf(v.getSectionFractions(), index, sectionFraction ?? null, size),
			words: text ? countWords(text) : null,
			scrolled: !!renderer.scrolled
		};
	}

	return {
		async open(url, element, hint = { name: 'book.epub', type: 'application/epub+zip' }, language) {
			host = element;
			let response: Response;
			try {
				response = await fetch(url, { credentials: 'include', signal: left.signal });
			} catch {
				throw new Error(t('common.error.cannotReach'));
			}
			if (response.status === 401) sessionEnded();
			if (response.status === 404) throw new Error(t('web.reader.notOnDisk'));
			if (!response.ok)
				throw new Error(t('web.reader.serverAnswered', { status: response.status }));
			const blob = await response.blob().catch(() => {
				// The connection broke in the middle of the book.
				throw new Error(t('common.error.cannotReach'));
			});
			left.signal.throwIfAborted();
			const file = new File([blob], hint.name, { type: hint.type });

			const v = document.createElement('foliate-view') as View;
			v.style.display = 'block';
			v.style.width = '100%';
			v.style.height = '100%';
			element.append(v);
			view = v;
			watchInput(v);
			// The scrollbar of the scrolled layout: a press on it reaches us, one in a chapter does not.
			v.addEventListener('pointerdown', () => (input.scrolledAt = Date.now()));
			try {
				await v.open(file);
			} catch (e) {
				v.remove();
				view = null;
				throw new Error(
					e instanceof Error && e.message
						? t('web.reader.cannotOpenWhy', { why: e.message })
						: t('web.reader.cannotOpen'),
					{ cause: e }
				);
			}
			if (left.signal.aborted) {
				v.close();
				v.remove();
				view = null;
				left.signal.throwIfAborted();
			}
			const { book } = v;
			bookLanguage = [v.language?.canonical, language];
			rtl = book.dir === 'rtl';
			fixed = v.isFixedLayout;

			// Layer 1 of 2 (the CSP is the other): refuse script files, clean every chapter.
			cleanBook(book);

			v.addEventListener('load', (event) => {
				const { doc } = (event as CustomEvent<{ doc: Document }>).detail;
				onSectionLoaded(doc);
			});
			// The chapter's overlay is attached right after this event.
			v.addEventListener('create-overlay', () =>
				setTimeout(() => {
					drawMarks();
					drawVoice();
				}, 0)
			);
			v.addEventListener('external-link', (event) => {
				event.preventDefault();
				const { href_ } = (event as CustomEvent<{ href_: string }>).detail;
				openExternal(href_);
			});
			v.addEventListener('link', (event) => {
				event.preventDefault();
				const { a, href } = (event as CustomEvent<{ a: Element; href: string }>).detail;
				const link: BookLink = {
					href,
					rect: boxOf(a.ownerDocument, a),
					note: noteOf(a, href),
					focus: () => (a as HTMLElement).focus?.({ preventScroll: true })
				};
				linkListeners.forEach((l) => l(link));
			});
			// foliate's own `relocate` has the position in the whole book but not inside the chapter;
			// the renderer's has the chapter fraction. The view's handler runs first (it was registered
			// first), so `lastLocation` is already current when this one runs.
			guardRender(v.renderer);
			v.renderer.addEventListener('relocate', (event) => {
				const detail = (event as CustomEvent<{ fraction?: number; reason?: string; size?: number }>)
					.detail;
				const loc = v.lastLocation;
				if (!loc) return;
				const r = relocation(v, detail.fraction, loc, detail.size);
				const place = r.cfi ?? String(r.fraction);
				r.turned = userTurned(detail.reason, input, Date.now(), place !== lastPlace);
				lastPlace = place;
				sectionIndex = r.sectionIndex;
				relocateListeners.forEach((l) => l(r));
				// What was selected moved with the page.
				clearTimeout(selectionTimer);
				selectionTimer = setTimeout(emitSelection, SELECTION_DELAY_MS);
			});

			return {
				title: titleOf(book),
				toc: toToc(book.toc),
				rtl,
				fixedLayout: fixed
			};
		},

		async restore(target) {
			const v = view;
			if (!v) return;
			try {
				if (target?.kind === 'cfi') {
					await v.init({ lastLocation: target.cfi });
				} else if (target?.kind === 'href') {
					// A saved `href` is a section id; MOBI/FB2 sections are numbered and cannot resolve one.
					const byId = v.book.sections.findIndex((s) => String(s.id) === target.href);
					const resolved = byId >= 0 ? { index: byId } : v.book.resolveHref(target.href);
					if (resolved) {
						await v.renderer.goTo({ index: resolved.index, anchor: target.progression });
					} else await v.init({});
				} else if (target?.kind === 'fraction') {
					await v.init({ lastLocation: { fraction: target.fraction } });
				} else {
					await v.init({});
				}
			} catch (e) {
				// A position that no longer fits the file (it was replaced): start from the beginning.
				console.warn('Cannot restore the saved position', e);
				await v.init({});
			}
		},

		next: async () => void (await view?.next()),
		prev: async () => void (await view?.prev()),
		goToHref: async (href) => void (await view?.goTo(href)),
		goToFraction: async (fraction) => void (await view?.goToFraction(fraction)),

		apply(settings, systemDark, faces) {
			const r = view?.renderer;
			if (!r || fixed) return;
			r.setAttribute('flow', settings.flow);
			r.setAttribute('gap', `${marginGap(settings.margin)}%`);
			r.setAttribute('max-inline-size', `${marginMaxInline(settings.margin)}px`);
			const still = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
			if (settings.flow === 'paginated' && !still) r.setAttribute('animated', '');
			else r.removeAttribute('animated');
			r.setStyles?.(epubCss(settings, systemDark, faces));
			// In the accent of the theme.
			if (voiced) drawVoice();
		},

		onRelocate(listener) {
			relocateListeners.push(listener);
		},

		onPicture(listener) {
			pictureListeners.push(listener);
		},

		onAction(listener) {
			actionListeners.push(listener);
		},

		onCommand(listener) {
			commandListeners.push(listener);
		},

		onSelection(listener) {
			selectionListeners.push(listener);
		},

		onLink(listener) {
			linkListeners.push(listener);
		},

		clearSelection() {
			for (const { doc } of contents()) doc.defaultView?.getSelection()?.removeAllRanges();
		},

		onMarkClick(listener) {
			markListeners.push(listener);
		},

		setMarks(list) {
			marks = new Map(list.map((m) => [m.id, m]));
			drawMarks();
		},

		pagePosition() {
			const v = view;
			const location = v?.lastLocation;
			if (!v || !location) return null;
			const content = contents().find((c) => c.index === sectionIndex);
			const visible = location.range;
			if (content && visible && visible.startContainer.ownerDocument === content.doc) {
				const start = visible.cloneRange();
				start.collapse(true);
				const described = describe(content.doc, content.index, start);
				if (described) {
					const nodes = textNodes(content.doc.body);
					const span = spanOfRange(nodes, visible);
					const snippet = span
						? quoteOf(
								textsOf(nodes),
								{ ...span, endIndex: span.startIndex, endOffset: span.startOffset },
								100
							).after
						: '';
					return annotationLocator(
						{ ...described.position, cfi: v.getCFI(content.index, start) },
						{ after: snippet.trim() }
					);
				}
			}
			// A fixed-layout page, or a page without text.
			return annotationLocator(
				{
					href: sectionHref(sectionIndex),
					type: EPUB_TYPE,
					title: location.tocItem?.label ?? null,
					progression: 0,
					totalProgression: location.fraction,
					cfi: location.cfi ?? null
				},
				{}
			);
		},

		onPage(locator) {
			const v = view;
			if (!v || sectionOf(locator) !== sectionIndex) return false;
			const content = contents().find((c) => c.index === sectionIndex);
			const visible = v.lastLocation?.range;
			if (!content || !visible) return locator.locations?.cfi === v.lastLocation?.cfi;
			const range = rangeIn(content.doc, sectionIndex, locator);
			if (!range) {
				// No CFI and no words (another program's bookmark): its place in the chapter.
				const at = locator.locations?.progression;
				const nodes = textNodes(content.doc.body);
				const span = spanOfRange(nodes, visible);
				if (at === undefined || !span) return false;
				const strs = textsOf(nodes);
				const start = quoteOf(strs, span).progression;
				const end = quoteOf(strs, {
					...span,
					startIndex: span.endIndex,
					startOffset: span.endOffset
				}).progression;
				return at >= start && at < end;
			}
			try {
				return visible.comparePoint(range.startContainer, range.startOffset) === 0;
			} catch {
				return false;
			}
		},

		async show(locator) {
			const v = view;
			if (!v) return;
			const index = sectionOf(locator);
			if (index === null) {
				const fraction = locator.locations?.totalProgression;
				if (fraction !== undefined) await v.goToFraction(fraction);
				return;
			}
			await v.renderer.goTo({
				index,
				anchor: (doc: Document) =>
					rangeIn(doc, index, locator) ?? locator.locations?.progression ?? 0
			});
			const content = contents().find((c) => c.index === index);
			const range = content && rangeIn(content.doc, index, locator);
			if (!content?.overlayer || !range || range.collapsed) return;
			content.overlayer.add(FLASH_KEY, range, Overlayer.outline, { color: cssValue('--accent') });
			clearTimeout(flashTimer);
			const overlayer = content.overlayer;
			flashTimer = setTimeout(() => overlayer.remove(FLASH_KEY), FLASH_MS);
		},

		async *search(query, signal) {
			const v = view;
			if (!v) return;
			const mine = (searchRun += 1);
			try {
				for await (const result of v.search({
					query,
					defaultLocale: v.language.canonical ?? 'en',
					drawOptions: { color: cssValue('--accent') }
				})) {
					if (signal.aborted) return;
					const update = fromFoliate(result);
					if (update) yield update;
					// Let the page breathe between chapters.
					await new Promise((resolve) => setTimeout(resolve, 0));
					if (signal.aborted) return;
				}
			} finally {
				// A cancelled search may have outlined one more chapter before it noticed.
				if (signal.aborted && mine === searchRun) v.clearSearch();
			}
		},

		clearSearch() {
			view?.clearSearch();
		},

		speech: () => (view && !fixed ? speechSource : null),

		language: () => view?.language.canonical ?? null,

		followHref: () => (view && !fixed && shown() ? sectionHref(sectionIndex) : null),

		async showChapter(href) {
			const v = view;
			const index = v?.book.sections.findIndex((s) => String(s.id) === href) ?? -1;
			const found = index >= 0 ? index : v?.book.resolveHref(href)?.index;
			if (v && found !== undefined) await v.renderer.goTo({ index: found, anchor: 0 });
		},

		pageSpan() {
			const content = shown();
			const visible = view?.lastLocation?.range;
			if (!content || !visible || visible.startContainer.ownerDocument !== content.doc) return null;
			let span = pageSpans.get(visible);
			if (!span) {
				span = {
					from: offsetOfPosition(content.doc, visible.startContainer, visible.startOffset),
					to: offsetOfPosition(content.doc, visible.endContainer, visible.endOffset)
				};
				pageSpans.set(visible, span);
			}
			return span;
		},

		markSentence(sentence) {
			voiced = sentence && { index: sectionIndex, sentence };
			return drawVoice();
		},

		locateText(sentence) {
			const content = shown();
			return content ? locateSentence(textOfDoc(content.doc), sentence) : null;
		},

		async revealText(offset) {
			const content = shown();
			const range = content && rangeOfText(content.doc, offset, offset + 1);
			if (range) await view?.renderer.scrollToAnchor(range);
		},

		placeOf(offset) {
			const v = view;
			const content = shown();
			if (!v || !content) return null;
			const { chars } = textOfDoc(content.doc);
			const range = rangeOfText(content.doc, offset, offset + 1);
			if (!range || chars.length === 0) return null;
			range.collapse(true);
			const progression = offset / chars.length;
			const fractions = v.getSectionFractions();
			const start = fractions[sectionIndex] ?? 0;
			const end = fractions[sectionIndex + 1] ?? 1;
			let item: { label?: string; href?: string } | null = null;
			try {
				item = v.getProgressOf(sectionIndex, range).tocItem ?? null;
			} catch {
				// no table of contents
			}
			return {
				fraction: start + progression * Math.max(0, end - start),
				href: sectionHref(sectionIndex),
				sectionIndex,
				sectionCount: v.book.sections.length,
				progression,
				cfi: v.getCFI(sectionIndex, range),
				tocLabel: item?.label?.trim() || null,
				tocHref: item?.href ?? null,
				screen: null,
				words: null,
				scrolled: !!v.renderer.scrolled
			};
		},

		onTextTap(listener) {
			textTap = listener;
		},

		destroy() {
			left.abort();
			clearTimeout(selectionTimer);
			clearTimeout(flashTimer);
			relocateListeners.length = 0;
			actionListeners.length = 0;
			commandListeners.length = 0;
			selectionListeners.length = 0;
			markListeners.length = 0;
			linkListeners.length = 0;
			pictureListeners.length = 0;
			marks.clear();
			voiced = null;
			textTap = () => false;
			// foliate's paginator watches its inner container for size changes but its destroy() stops
			// watching the paginator element itself, so a later resize (a rotated phone, a resized
			// window) re-renders a closed book and throws. Make that last render a no-op.
			const renderer = (view as unknown as { renderer?: { render?: () => void } } | null)?.renderer;
			try {
				view?.close();
			} catch {
				// already closed
			}
			if (renderer) renderer.render = () => {};
			view?.remove();
			view = null;
			host = null;
		}
	};
}

/**
 * foliate's paginator lays the chapter out again on every resize (`render()`), also while the next
 * chapter's document is still loading and has no `<body>` yet; that throws a TypeError ("Cannot
 * destructure property 'style' of null") and left the page half laid out. The chapter's `load` lays it
 * out again, so such a render is skipped. Assigning on the instance also covers foliate's own
 * `this.render()` calls and its ResizeObserver.
 */
function guardRender(renderer: unknown): void {
	const target = renderer as { render?: () => void } | null;
	const original = target?.render?.bind(target);
	if (!target || !original) return;
	target.render = () => {
		try {
			original();
		} catch (error) {
			if (!(error instanceof TypeError)) throw error;
		}
	};
}
