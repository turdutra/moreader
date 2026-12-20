// The EPUB engine: the ONLY module that imports foliate-js (src/vendor/foliate-js, see its README).
// The rest of the app talks to the small `EpubEngine` interface below, so the engine can be swapped
// (for example for the Readium ts-toolkit, ADR 0010) without touching the reader page.
//
// Security: book content is untrusted. Scripts must not run, and the page's CSP forbids them (ADR
// 0009). This module adds a second layer: script resources are refused and every chapter is
// stripped of <script>, <iframe>, event handlers and `javascript:` URLs before it is shown.
import '../../vendor/foliate-js/view.js';
import type {
	FoliateBook,
	FoliateLocation,
	FoliateTocItem,
	FoliateTransformEvent,
	View
} from '../../vendor/foliate-js/view.js';
import { actionForKey, actionForTap, type PageAction } from './pageActions';
import { isMarkupType, sanitizeMarkup } from './sanitize';
import { epubCss, marginGap, marginMaxInline, type ReaderSettings } from './settings';
import type { RestoreTarget } from './locator';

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
	open(url: string, host: HTMLElement, hint?: FileHint): Promise<BookInfo>;
	/** Show the saved position (or the first page when there is none). */
	restore(target: RestoreTarget | null): Promise<void>;
	next(): Promise<void>;
	prev(): Promise<void>;
	goToHref(href: string): Promise<void>;
	goToFraction(fraction: number): Promise<void>;
	/** Apply layout and theme; `systemDark` resolves the `auto` theme. */
	apply(settings: ReaderSettings, systemDark: boolean): void;
	onRelocate(listener: (r: Relocation) => void): void;
	/** A key was pressed or the page was tapped (also inside the book's frame). */
	onAction(listener: (a: PageAction) => void): void;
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

/** Only web links open outside the reader, and never with access to this page. */
function openExternal(href: string): void {
	try {
		const url = new URL(href, 'https://invalid.example');
		if (url.protocol === 'http:' || url.protocol === 'https:') {
			window.open(href, '_blank', 'noopener,noreferrer');
		}
	} catch {
		// not a URL: ignore
	}
}

export function createEpubEngine(): EpubEngine {
	let view: View | null = null;
	let host: HTMLElement | null = null;
	let rtl = false;
	let fixed = false;
	const relocateListeners: ((r: Relocation) => void)[] = [];
	const actionListeners: ((a: PageAction) => void)[] = [];
	const emitAction = (a: PageAction) => actionListeners.forEach((l) => l(a));

	function onSectionLoaded(doc: Document): void {
		doc.addEventListener('keydown', (e) => {
			const a = actionForKey(e.key, rtl);
			if (a) {
				e.preventDefault();
				emitAction(a);
			}
		});
		doc.addEventListener('click', (e) => {
			// Links are handled by foliate; a text selection must not turn the page.
			if ((e.target as Element | null)?.closest?.('a[href]')) return;
			if (doc.defaultView?.getSelection()?.toString()) return;
			const frame = doc.defaultView?.frameElement;
			if (!frame || !host) return;
			const x = frame.getBoundingClientRect().left + e.clientX - host.getBoundingClientRect().left;
			emitAction(actionForTap(x, host.getBoundingClientRect().width, rtl));
		});
	}

	function relocation(
		v: View,
		sectionFraction: number | undefined,
		loc: FoliateLocation
	): Relocation {
		const index = loc.section.current;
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
			tocHref: loc.tocItem?.href ?? null
		};
	}

	return {
		async open(url, element, hint = { name: 'book.epub', type: 'application/epub+zip' }) {
			host = element;
			let response: Response;
			try {
				response = await fetch(url, { credentials: 'include' });
			} catch {
				throw new Error('Cannot reach the server.');
			}
			if (response.status === 404) throw new Error('This book is not on disk right now.');
			if (!response.ok) throw new Error(`The server answered ${response.status}.`);
			const blob = await response.blob();
			const file = new File([blob], hint.name, { type: hint.type });

			const v = document.createElement('foliate-view') as View;
			v.style.display = 'block';
			v.style.width = '100%';
			v.style.height = '100%';
			element.append(v);
			view = v;
			try {
				await v.open(file);
			} catch (e) {
				v.remove();
				view = null;
				throw new Error(
					e instanceof Error && e.message
						? `Cannot open this book: ${e.message}`
						: 'Cannot open this book.',
					{ cause: e }
				);
			}
			const { book } = v;
			rtl = book.dir === 'rtl';
			fixed = v.isFixedLayout;

			// Layer 1 of 2 (the CSP is the other): refuse script files, clean every chapter.
			book.transformTarget?.addEventListener('load', (event) => {
				const detail = (event as FoliateTransformEvent).detail;
				if (detail.isScript) detail.allow = false;
			});
			book.transformTarget?.addEventListener('data', (event) => {
				const detail = (event as FoliateTransformEvent).detail;
				if (!isMarkupType(detail.type)) return;
				const type = detail.type as string;
				detail.data = Promise.resolve(detail.data).then((data) =>
					typeof data === 'string' ? sanitizeMarkup(data, type) : data
				);
			});

			v.addEventListener('load', (event) => {
				const { doc } = (event as CustomEvent<{ doc: Document }>).detail;
				onSectionLoaded(doc);
			});
			v.addEventListener('external-link', (event) => {
				event.preventDefault();
				const { href_ } = (event as CustomEvent<{ href_: string }>).detail;
				openExternal(href_);
			});
			// foliate's own `relocate` has the position in the whole book but not inside the chapter;
			// the renderer's has the chapter fraction. The view's handler runs first (it was registered
			// first), so `lastLocation` is already current when this one runs.
			v.renderer.addEventListener('relocate', (event) => {
				const detail = (event as CustomEvent<{ fraction?: number }>).detail;
				const loc = v.lastLocation;
				if (!loc) return;
				const r = relocation(v, detail.fraction, loc);
				relocateListeners.forEach((l) => l(r));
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

		apply(settings, systemDark) {
			const r = view?.renderer;
			if (!r || fixed) return;
			r.setAttribute('flow', settings.flow);
			r.setAttribute('gap', `${marginGap(settings.margin)}%`);
			r.setAttribute('max-inline-size', `${marginMaxInline(settings.margin)}px`);
			if (settings.flow === 'paginated') r.setAttribute('animated', '');
			else r.removeAttribute('animated');
			r.setStyles?.(epubCss(settings, systemDark));
		},

		onRelocate(listener) {
			relocateListeners.push(listener);
		},

		onAction(listener) {
			actionListeners.push(listener);
		},

		destroy() {
			relocateListeners.length = 0;
			actionListeners.length = 0;
			try {
				view?.close();
			} catch {
				// already closed
			}
			view?.remove();
			view = null;
			host = null;
		}
	};
}
