// Not part of foliate-js: our hand-written types for the small part of `view.js` that
// src/lib/reader/epub.ts uses. TypeScript resolves `view.js` to this file (a `.d.ts` beside a `.js`
// wins), so the vendored JavaScript itself is never type-checked.

import type { FoliateSearchResult } from '../../lib/search/results';
import type { Overlayer } from './overlayer.js';

export interface FoliateTocItem {
	label: string;
	href: string;
	subitems?: FoliateTocItem[];
}

export interface FoliateSection {
	/** The href of the section inside the EPUB. */
	id: string;
	linear?: string;
	createDocument?: () => Document | Promise<Document>;
}

export interface FoliateTransformEvent extends CustomEvent {
	detail: {
		type?: string;
		name?: string;
		isScript?: boolean;
		allow?: boolean | Promise<boolean>;
		data?: string | Blob | Promise<string | Blob>;
	};
}

export interface FoliateBook {
	sections: FoliateSection[];
	toc?: FoliateTocItem[];
	dir?: string;
	metadata?: { title?: string | Record<string, string> };
	transformTarget?: EventTarget;
	rendition?: { layout?: string };
	resolveHref(href: string): { index: number; anchor?: unknown } | undefined;
}

export interface FoliateLocation {
	/** The visible part of the chapter. */
	range?: Range;
	fraction: number;
	section: { current: number; total: number };
	location: { current: number; next: number; total: number };
	tocItem?: FoliateTocItem | null;
	cfi?: string;
}

export interface FoliateRenderer extends HTMLElement {
	goTo(target: { index: number; anchor?: unknown }): Promise<void>;
	setStyles?(css: string | [string, string]): void;
	prev(distance?: number): Promise<void>;
	next(distance?: number): Promise<void>;
	getContents(): { index: number; doc: Document; overlayer?: Overlayer }[];
	scrollToAnchor(anchor: Range | number, select?: boolean): Promise<void>;
	nextSection(): Promise<void>;
	/** The paginator's (not the fixed layout's): the screen's and the chapter's length in px. */
	readonly size?: number;
	readonly viewSize?: number;
	readonly scrolled?: boolean;
}

/** foliate's read-aloud helper over one chapter: each call answers with a block as SSML. */
export interface FoliateTTS {
	doc: Document;
	start(): string | undefined;
	next(): string | undefined;
	prev(): string | undefined;
	from(range: Range): string | undefined;
	setMark(mark: string): void;
}

export class View extends HTMLElement {
	book: FoliateBook;
	renderer: FoliateRenderer;
	lastLocation: FoliateLocation | null;
	isFixedLayout: boolean;
	language: { canonical?: string };
	tts?: FoliateTTS | null;
	initTTS(granularity: 'word' | 'sentence', highlight: (range: Range) => void): Promise<void>;
	search(options: {
		query: string;
		defaultLocale?: string;
		drawOptions?: { color?: string };
	}): AsyncGenerator<FoliateSearchResult>;
	clearSearch(): void;
	getCFI(index: number, range?: Range): string;
	resolveCFI(cfi: string): { index: number; anchor: (doc: Document) => Range | Element | number };
	getSectionFractions(): number[];
	getProgressOf(index: number, range: Range): { tocItem?: FoliateTocItem | null };
	open(book: File | Blob | string): Promise<void>;
	close(): void;
	init(options: { lastLocation?: unknown; showTextStart?: boolean }): Promise<void>;
	goTo(target: unknown): Promise<unknown>;
	goToFraction(fraction: number): Promise<void>;
	prev(distance?: number): Promise<void>;
	next(distance?: number): Promise<void>;
	goLeft(): Promise<void>;
	goRight(): Promise<void>;
}
