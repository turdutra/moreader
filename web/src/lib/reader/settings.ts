// Reader preferences (font size, line height, margins, theme, page or scroll) and the CSS they
// turn into. Pure, except `loadSettings`/`saveSettings`, which take the storage as an argument.
// The same settings apply to every book on this device (localStorage), not per user.

export type Flow = 'paginated' | 'scrolled';
export type Theme = 'auto' | 'light' | 'dark' | 'sepia';
export type Margin = 'narrow' | 'normal' | 'wide';

export interface ReaderSettings {
	flow: Flow;
	/** Text size in percent of the book's own size. */
	fontPercent: number;
	/** Line height as a multiple of the font size. */
	lineHeight: number;
	margin: Margin;
	theme: Theme;
}

export const DEFAULT_SETTINGS: ReaderSettings = {
	flow: 'paginated',
	fontPercent: 100,
	lineHeight: 1.5,
	margin: 'normal',
	theme: 'auto'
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
		theme: o.theme === 'light' || o.theme === 'dark' || o.theme === 'sepia' ? o.theme : d.theme
	};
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
export function epubCss(settings: ReaderSettings, systemDark: boolean): string {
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
`;
}
