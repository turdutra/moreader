// Reader preferences (font size, line height, margins, theme, page or scroll) and the CSS they
// turn into. Pure, except `loadSettings`/`saveSettings`, which take the storage as an argument.
// The same settings apply to every book on this device (localStorage), not per user.

export type Flow = 'paginated' | 'scrolled';
export type Theme = 'auto' | 'light' | 'dark' | 'sepia';
export type Margin = 'narrow' | 'normal' | 'wide';
/** The book's own font, one of ours, or one the user uploaded (`own:<id>`). */
export type FontChoice = 'book' | 'serif' | 'sans' | 'dyslexic' | `own:${number}`;

export interface ReaderSettings {
	flow: Flow;
	/** Text size in percent of the book's own size. */
	fontPercent: number;
	/** Line height as a multiple of the font size. */
	lineHeight: number;
	margin: Margin;
	theme: Theme;
	font: FontChoice;
	/** Both edges straight, with hyphenation. Off: as the book has it. */
	justified: boolean;
}

export const DEFAULT_SETTINGS: ReaderSettings = {
	flow: 'paginated',
	fontPercent: 100,
	lineHeight: 1.5,
	margin: 'normal',
	theme: 'auto',
	font: 'book',
	justified: false
};

export const FONT_PERCENT_MIN = 70;
export const FONT_PERCENT_MAX = 220;
export const FONT_PERCENT_STEP = 10;
export const LINE_HEIGHT_MIN = 1.2;
export const LINE_HEIGHT_MAX = 2.2;
export const LINE_HEIGHT_STEP = 0.1;

const STORAGE_KEY = 'moreader.reader.settings';

function clampStep(
	value: number,
	min: number,
	max: number,
	step: number,
	fallback: number
): number {
	if (!Number.isFinite(value)) return fallback;
	const clamped = Math.min(max, Math.max(min, value));
	// Round to the step grid (and to two decimals, so 1.2 + 0.1 does not become 1.3000000000000003).
	return Math.round(Math.round((clamped - min) / step) * step * 100 + min * 100) / 100;
}

/** Make any object (for example parsed from storage) a valid `ReaderSettings`. */
export function normalizeSettings(raw: unknown): ReaderSettings {
	const o = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<string, unknown>;
	const d = DEFAULT_SETTINGS;
	return {
		flow: o.flow === 'scrolled' ? 'scrolled' : 'paginated',
		fontPercent: clampStep(
			Number(o.fontPercent ?? d.fontPercent),
			FONT_PERCENT_MIN,
			FONT_PERCENT_MAX,
			FONT_PERCENT_STEP,
			d.fontPercent
		),
		lineHeight: clampStep(
			Number(o.lineHeight ?? d.lineHeight),
			LINE_HEIGHT_MIN,
			LINE_HEIGHT_MAX,
			LINE_HEIGHT_STEP,
			d.lineHeight
		),
		margin: o.margin === 'narrow' || o.margin === 'wide' ? o.margin : d.margin,
		theme: o.theme === 'light' || o.theme === 'dark' || o.theme === 'sepia' ? o.theme : d.theme,
		font: isFontChoice(o.font) ? o.font : d.font,
		justified: o.justified === true
	};
}

function isFontChoice(value: unknown): value is FontChoice {
	return typeof value === 'string' && /^(book|serif|sans|dyslexic|own:[1-9]\d{0,15})$/.test(value);
}

/** The id of an uploaded font, when one is chosen. */
export function ownFontId(font: FontChoice): number | null {
	return font.startsWith('own:') ? Number(font.slice(4)) : null;
}

// --- "Only for this book" ---

/** The settings about type, which a book can have for itself; the theme and the layout stay general. */
export const BOOK_KEYS = ['font', 'fontPercent', 'lineHeight', 'margin', 'justified'] as const;
export type BookSettings = Pick<ReaderSettings, (typeof BOOK_KEYS)[number]>;

const BOOKS_KEY = 'moreader.reader.books';
/** Books with settings of their own that are remembered; the one unused longest goes first. */
export const MAX_BOOK_SETTINGS = 200;

function bookEntries(storage: Pick<Storage, 'getItem'> | null): [number, unknown][] {
	try {
		const parsed: unknown = JSON.parse(storage?.getItem(BOOKS_KEY) ?? '[]');
		if (!Array.isArray(parsed)) return [];
		return parsed.filter(
			(e): e is [number, unknown] => Array.isArray(e) && typeof e[0] === 'number'
		);
	} catch {
		return [];
	}
}

export function bookPart(s: ReaderSettings): BookSettings {
	const { font, fontPercent, lineHeight, margin, justified } = s;
	return { font, fontPercent, lineHeight, margin, justified };
}

/** The settings a book has for itself, or `null`. */
export function loadBookSettings(
	storage: Pick<Storage, 'getItem'> | null,
	book: number
): BookSettings | null {
	const found = bookEntries(storage).find(([id]) => id === book);
	return found ? bookPart(normalizeSettings(found[1])) : null;
}

/** Keep (`settings`) or drop (`null`) the settings of a book. */
export function saveBookSettings(
	storage: Pick<Storage, 'getItem' | 'setItem'> | null,
	book: number,
	settings: BookSettings | null
): void {
	const others = bookEntries(storage).filter(([id]) => id !== book);
	const all = settings ? [[book, settings], ...others] : others;
	try {
		storage?.setItem(BOOKS_KEY, JSON.stringify(all.slice(0, MAX_BOOK_SETTINGS)));
	} catch {
		// private mode or a full disk
	}
}

export function loadSettings(storage: Pick<Storage, 'getItem'> | null): ReaderSettings {
	try {
		const text = storage?.getItem(STORAGE_KEY);
		return normalizeSettings(text ? JSON.parse(text) : null);
	} catch {
		return { ...DEFAULT_SETTINGS };
	}
}

export function saveSettings(storage: Pick<Storage, 'setItem'> | null, s: ReaderSettings): void {
	try {
		storage?.setItem(STORAGE_KEY, JSON.stringify(s));
	} catch {
		// private mode or a full disk: the settings just last for this visit
	}
}

export interface ThemeColors {
	background: string;
	text: string;
	link: string;
	/** Light or dark scheme, for form controls and scrollbars inside the book. */
	scheme: 'light' | 'dark';
}

// The reader themes of the brand (docs/brand/BRAND.md, tokens in docs/brand/tokens.json):
// `light` is "paper", `dark` is "night". The stored names are older than the brand names and stay,
// so saved preferences keep working. Text/background contrast is at least 7:1 (AAA).
const THEMES: Record<Exclude<Theme, 'auto'>, ThemeColors> = {
	light: { background: '#fdfaf4', text: '#2a1f1e', link: '#a80240', scheme: 'light' },
	dark: { background: '#141011', text: '#ddd3ce', link: '#ff8fb0', scheme: 'dark' },
	sepia: { background: '#f4ecd8', text: '#433422', link: '#8a1b45', scheme: 'light' }
};

/** The colours of a theme; `auto` follows the system setting (`systemDark`). */
export function themeColors(theme: Theme, systemDark: boolean): ThemeColors {
	if (theme === 'auto') return systemDark ? THEMES.dark : THEMES.light;
	return THEMES[theme];
}

/** The column gap (percent of the page width) that gives each margin choice. */
export function marginGap(margin: Margin): number {
	return margin === 'narrow' ? 3 : margin === 'wide' ? 12 : 7;
}

/** The widest text column (px) per margin choice; the paginator centres it on wide screens. */
export function marginMaxInline(margin: Margin): number {
	return margin === 'narrow' ? 960 : margin === 'wide' ? 560 : 720;
}

/**
 * The CSS injected into every chapter of an EPUB. `!important` is needed to win over the book's
 * own style sheet. Sizes use `rem` on purpose: they follow the root size we set.
 * A footnote is hidden because its link shows it (notes.ts). Endnotes and other notes stay on their
 * page: a chapter of notes would be empty without them.
 */
export function epubCss(
	settings: ReaderSettings,
	systemDark: boolean,
	faces: FontFace[] = []
): string {
	const c = themeColors(settings.theme, systemDark);
	return `
    @namespace epub "http://www.idpf.org/2007/ops";
    :root {
        color-scheme: ${c.scheme};
        font-size: ${settings.fontPercent}% !important;
    }
    html, body {
        background-color: ${c.background} !important;
        color: ${c.text} !important;
    }
    a:link, a:visited { color: ${c.link} !important; }
    body, p, li, dd, dt, blockquote, td, th, pre {
        font-size: 1rem !important;
    }
    p, li, dd, dt, blockquote, div {
        line-height: ${settings.lineHeight} !important;
    }
    img, svg, video { max-width: 100%; }
    pre { white-space: pre-wrap !important; }
    aside[epub|type~="footnote"] { display: none; }
${fontCss(settings.font, faces)}${settings.justified ? JUSTIFY_CSS : ''}`;
}

/** One file of a font the book's frame loads. The URL is absolute: a chapter is a `blob:` page. */
export interface FontFace {
	url: string;
	weight?: number;
	style?: 'normal' | 'italic';
}

const LOADED_FAMILY = 'moreader-chosen';
/** Everything but code and formulas, which need their own letters. */
const TEXT = 'body, body :not(pre, pre *, code, code *, kbd, samp, tt, math, math *)';

function fontCss(font: FontChoice, faces: FontFace[]): string {
	let family: string;
	let css = '';
	if (font === 'book') return '';
	if (font === 'serif')
		family = "Georgia, 'Times New Roman', serif"; // i18n-ignore
	else if (font === 'sans') family = 'system-ui, -apple-system, Roboto, Arial, sans-serif';
	else {
		// A font that cannot be loaded (deleted, or no address yet) leaves the book's own.
		if (faces.length === 0) return '';
		family = `'${LOADED_FAMILY}', ${font === 'dyslexic' ? 'sans-serif' : 'serif'}`;
		css = faces
			.map(
				(f) =>
					`    @font-face { font-family: '${LOADED_FAMILY}'; src: url("${f.url.replace(/["\\\n]/g, '')}");` +
					` font-weight: ${f.weight ?? '100 900'}; font-style: ${f.style ?? 'normal'}; font-display: swap; }\n`
			)
			.join('');
	}
	return `${css}    ${TEXT} { font-family: ${family} !important; }\n`;
}

// Verse, headings, code, tables and what a book centres or sets right are never justified.
const NOT_JUSTIFIED = [
	'[epub|type~="z3998:verse"] *',
	'[epub|type~="z3998:poem"] *',
	'[class*="verse" i]',
	'[class*="verse" i] *',
	'[class*="poem" i]',
	'[class*="poem" i] *',
	'[class*="poetry" i] *',
	'[class*="center" i]',
	'[class*="centre" i]',
	'[class*="right" i]',
	'[align="center"]',
	'[align="right"]',
	'[style*="center"]',
	'table *',
	'pre *',
	'nav *'
].join(', ');

const JUSTIFY_CSS = `    :is(p, li, dd):not(${NOT_JUSTIFIED}) {
        text-align: justify !important;
        -webkit-hyphens: auto !important;
        hyphens: auto !important;
    }
`;
