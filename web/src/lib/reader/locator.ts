// Positions as Readium Locators (PLAN.md: "locator_json follows the Readium Locator format").
// Pure helpers: no DOM, no network. The EPUB reader, the PDF reader and the audio player each build
// a locator here, and read one back when they restore a position (including one that another
// client, such as the Android app, saved).

/** The `locations` of a Readium Locator, plus `cfi` (an extension; Readium allows more keys). */
export interface Locations {
	/** Position inside the resource (chapter file), 0 to 1. */
	progression?: number;
	/** Position in the whole publication, 0 to 1. */
	totalProgression?: number;
	/** 1-based ordinal position (the page, for a PDF). */
	position?: number;
	/** EPUB CFI of the start of the visible text. */
	cfi?: string;
	fragments?: string[];
}

export type Locator = {
	href: string;
	type?: string;
	title?: string;
	locations?: Locations;
	text?: { before?: string; highlight?: string; after?: string };
};

export const EPUB_TYPE = 'application/xhtml+xml';
export const PDF_TYPE = 'application/pdf';

/** A number clamped to 0..1; NaN and non-numbers become `fallback`. */
export function clampUnit(value: unknown, fallback = 0): number {
	if (typeof value !== 'number' || !Number.isFinite(value)) return fallback;
	return Math.min(1, Math.max(0, value));
}

/** A fraction (0..1) as the percent the server stores (0..100, two decimals). */
export function percentOf(fraction: number): number {
	return Math.round(clampUnit(fraction) * 10000) / 100;
}

export interface EpubPosition {
	/** The chapter file the reader is in (`book.sections[i].id`). */
	href: string;
	title?: string | null;
	/** Position inside that chapter, 0 to 1. */
	progression: number | null;
	/** Position in the whole book, 0 to 1. */
	totalProgression: number;
	cfi?: string | null;
}

export function epubLocator(p: EpubPosition): Locator {
	const locations: Locations = { totalProgression: clampUnit(p.totalProgression) };
	if (p.progression !== null) locations.progression = clampUnit(p.progression);
	if (p.cfi) locations.cfi = p.cfi;
	const locator: Locator = { href: p.href, type: EPUB_TYPE, locations };
	if (p.title) locator.title = p.title;
	return locator;
}

/** Accept a JSON value from the server as a Locator, or null if it is not one. */
export function parseLocator(value: unknown): Locator | null {
	if (typeof value !== 'object' || value === null || Array.isArray(value)) return null;
	const v = value as Record<string, unknown>;
	if (typeof v.href !== 'string') return null;
	const locator: Locator = { href: v.href };
	if (typeof v.type === 'string') locator.type = v.type;
	if (typeof v.title === 'string') locator.title = v.title;
	const l = v.locations;
	if (typeof l === 'object' && l !== null && !Array.isArray(l)) {
		const raw = l as Record<string, unknown>;
		const locations: Locations = {};
		for (const key of ['progression', 'totalProgression'] as const) {
			if (typeof raw[key] === 'number' && Number.isFinite(raw[key])) {
				locations[key] = clampUnit(raw[key]);
			}
		}
		if (typeof raw.position === 'number' && Number.isFinite(raw.position)) {
			locations.position = raw.position;
		}
		if (typeof raw.cfi === 'string' && raw.cfi !== '') locations.cfi = raw.cfi;
		if (Array.isArray(raw.fragments)) {
			locations.fragments = raw.fragments.filter((f): f is string => typeof f === 'string');
		}
		locator.locations = locations;
	}
	return locator;
}

/** Where to reopen an EPUB: the best thing the locator can say. */
export type RestoreTarget =
	| { kind: 'cfi'; cfi: string }
	| { kind: 'href'; href: string; progression: number }
	| { kind: 'fraction'; fraction: number };

/**
 * The most exact target a locator gives: its CFI, else the chapter and the place in it (what the
 * Android app saves), else the position in the whole book. Null if there is nothing to restore.
 */
export function restoreTarget(locator: Locator | null): RestoreTarget | null {
	if (!locator) return null;
	const l = locator.locations;
	if (l?.cfi) return { kind: 'cfi', cfi: l.cfi };
	if (locator.href && l?.progression !== undefined) {
		return { kind: 'href', href: locator.href, progression: l.progression };
	}
	if (l?.totalProgression !== undefined) return { kind: 'fraction', fraction: l.totalProgression };
	return null;
}

/** A PDF position: the page, 1-based. */
export function pdfLocator(page: number, pages: number): Locator {
	const total = Math.max(1, Math.floor(pages));
	const p = Math.min(total, Math.max(1, Math.floor(page)));
	return {
		href: 'pdf',
		type: PDF_TYPE,
		locations: {
			position: p,
			progression: clampUnit((p - 1) / total),
			totalProgression: clampUnit(p / total)
		}
	};
}

/** The page a stored locator points at, or null. */
export function pdfPageOf(locator: Locator | null, pages: number): number | null {
	const position = locator?.locations?.position;
	if (typeof position !== 'number' || !Number.isFinite(position)) return null;
	return Math.min(Math.max(1, Math.floor(pages)), Math.max(1, Math.floor(position)));
}

/** Percent of a PDF read when the reader is on `page` (the last page counts as 100). */
export function pdfPercent(page: number, pages: number): number {
	return pages <= 0 ? 0 : percentOf(page / pages);
}

/**
 * What the audio player stores in `locator`: the file being played, the position in the whole
 * audiobook (`position_s`, same as the `position_s` of the progress row) and in that file
 * (`offset_s`, so a client can open the right file without knowing the other lengths).
 */
export type AudioLocator = {
	file_id: number;
	position_s: number;
	offset_s: number;
	total_s?: number;
};

export function audioLocator(
	fileId: number,
	positionS: number,
	offsetS: number,
	totalS: number | null
): AudioLocator {
	const locator: AudioLocator = {
		file_id: fileId,
		position_s: Math.max(0, positionS),
		offset_s: Math.max(0, offsetS)
	};
	if (totalS !== null && Number.isFinite(totalS)) locator.total_s = totalS;
	return locator;
}

/** Percent (0..100) of an audiobook listened to, from seconds. */
export function audioPercent(positionS: number, totalS: number | null): number {
	if (totalS === null || !(totalS > 0)) return 0;
	return percentOf(positionS / totalS);
}
