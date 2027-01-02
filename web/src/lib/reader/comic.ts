// The comic and manga reader's logic (ADR 0012): spreads, navigation, webtoon scroll maths, image
// widths, preloading, zoom, per-series settings and the position locator. Pure, except
// `loadComicSettings`/`saveComicSettings`, which take the storage as an argument. The component
// (`ComicReader.svelte`) only wires these to the DOM.
import { clampUnit, percentOf } from './locator';
import type { PageAction } from './pageActions';

export type Direction = 'ltr' | 'rtl';
export type ReaderMode = 'single' | 'double' | 'webtoon';
export type ModeSetting = 'auto' | ReaderMode;
export type DirectionSetting = 'auto' | Direction;
export type Fit = 'width' | 'height' | 'original';

/** The reading direction a work can carry (ADR 0012): `webtoon` means vertical scroll. */
export type WorkDirection = 'ltr' | 'rtl' | 'webtoon';

export interface PageDims {
	width?: number | null;
	height?: number | null;
}

// --- spreads -------------------------------------------------------------------------------------

export interface SpreadOptions {
	/** Two pages side by side; false shows every page alone. */
	double: boolean;
	/** Page 1 is a cover and stands alone (default true). */
	coverAlone?: boolean;
	/** A landscape page is already a spread: it stands alone and the pairing starts again after it. */
	isWide?: (index: number) => boolean;
	/** A page read in two halves is there twice, one after the other (`halfOf`); only when one page is shown. */
	split?: (index: number) => boolean;
}

/** True for a page known to be wider than tall. */
export function isLandscape(dims: PageDims | undefined): boolean {
	return (
		!!dims &&
		typeof dims.width === 'number' &&
		typeof dims.height === 'number' &&
		dims.width > dims.height
	);
}

/**
 * Group the pages (0-based positions) into what is on screen at once, in reading order. A spread
 * lists its pages in reading order, not on-screen order (see `screenOrder`).
 */
export function buildSpreads(count: number, options: SpreadOptions): number[][] {
	const coverAlone = options.coverAlone ?? true;
	const wide = options.isWide ?? (() => false);
	const spreads: number[][] = [];
	let i = 0;
	while (i < count) {
		const alone = !options.double || (i === 0 && coverAlone) || wide(i);
		if (!alone && i + 1 < count && !wide(i + 1)) {
			spreads.push([i, i + 1]);
			i += 2;
		} else {
			spreads.push([i]);
			if (!options.double && options.split?.(i)) spreads.push([i]);
			i += 1;
		}
	}
	return spreads;
}

/** Which half of its page the spread at `index` shows: 0 first in reading order, 1 second, null the whole. */
export function halfOf(spreads: number[][], index: number): 0 | 1 | null {
	const here = spreads[index];
	if (!here || here.length !== 1) return null;
	if (spreads[index - 1]?.length === 1 && spreads[index - 1][0] === here[0]) return 1;
	if (spreads[index + 1]?.length === 1 && spreads[index + 1][0] === here[0]) return 0;
	return null;
}

/** The index of the spread that shows `page` (clamped into range). */
export function spreadIndexOf(spreads: number[][], page: number): number {
	if (spreads.length === 0) return 0;
	const found = spreads.findIndex((s) => s.includes(page));
	if (found >= 0) return found;
	return page < 0 ? 0 : spreads.length - 1;
}

/** Left-to-right order on screen: a right-to-left book puts the first page on the right. */
export function screenOrder(spread: number[], direction: Direction): number[] {
	return direction === 'rtl' ? [...spread].reverse() : [...spread];
}

export interface Step {
	/** The spread to show. */
	index: number;
	/** The move went past the first or last spread (the index did not change). */
	edge: 'start' | 'end' | null;
}

/** One step forward or back through `total` spreads. */
export function stepSpread(index: number, total: number, action: 'next' | 'prev'): Step {
	if (total <= 0) return { index: 0, edge: null };
	const last = total - 1;
	const here = Math.min(last, Math.max(0, index));
	if (action === 'next')
		return here >= last ? { index: last, edge: 'end' } : { index: here + 1, edge: null };
	return here <= 0 ? { index: 0, edge: 'start' } : { index: here - 1, edge: null };
}

// --- keys, taps, swipes --------------------------------------------------------------------------

export type ComicAction = PageAction | 'first' | 'last';

/**
 * What a key does. The arrows follow the reading direction (right-to-left flips them); Space and
 * the page keys always mean forward and back. In a webtoon the browser scrolls, so only Home and
 * End are ours.
 */
export function comicKeyAction(
	key: string,
	options: { rtl: boolean; webtoon?: boolean; shift?: boolean }
): ComicAction | null {
	if (key === 'Home') return 'first';
	if (key === 'End') return 'last';
	if (options.webtoon) return null;
	switch (key) {
		case 'ArrowRight':
			return options.rtl ? 'prev' : 'next';
		case 'ArrowLeft':
			return options.rtl ? 'next' : 'prev';
		case 'PageDown':
			return 'next';
		case 'PageUp':
			return 'prev';
		case ' ':
			return options.shift ? 'prev' : 'next';
		default:
			return null;
	}
}

/**
 * A horizontal swipe turns the page: dragging the page to the left shows what comes next in a
 * left-to-right book, and what came before in a right-to-left one. Short or mostly vertical moves
 * are not swipes.
 */
export function swipeAction(
	dx: number,
	dy: number,
	rtl: boolean,
	minDistance = 50
): 'next' | 'prev' | null {
	if (Math.abs(dx) < minDistance || Math.abs(dx) < Math.abs(dy) * 1.5) return null;
	const towardLeft = dx < 0;
	return towardLeft !== rtl ? 'next' : 'prev';
}

// --- zoom ----------------------------------------------------------------------------------------

export const ZOOM_MIN = 1;
export const ZOOM_MAX = 4;
export const ZOOM_STEP = 0.25;

export function clampZoom(zoom: number): number {
	if (!Number.isFinite(zoom)) return ZOOM_MIN;
	return Math.round(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom)) * 100) / 100;
}

/** The zoom while two fingers move from `startDistance` apart to `distance` apart. */
export function pinchZoom(startZoom: number, startDistance: number, distance: number): number {
	if (!(startDistance > 0) || !Number.isFinite(distance)) return clampZoom(startZoom);
	return clampZoom(startZoom * (distance / startDistance));
}

/** Ctrl + wheel: scrolling up (negative `deltaY`) zooms in. */
export function wheelZoom(zoom: number, deltaY: number): number {
	return clampZoom(zoom * Math.exp(-deltaY * 0.01));
}

export function stepZoom(zoom: number, direction: 1 | -1): number {
	return clampZoom(zoom + direction * ZOOM_STEP);
}

// --- image widths and preloading -----------------------------------------------------------------

/** The widths (px) the reader asks the server for: few steps, so the cache is reused. */
export const WIDTH_STEPS = [320, 480, 640, 800, 1024, 1280, 1600, 2048, 2560, 3200] as const;

/** The smallest step that is at least `px`; `undefined` (the original image) beyond the last. */
export function bucketWidth(px: number): number | undefined {
	if (!Number.isFinite(px) || px <= 0) return WIDTH_STEPS[0];
	return WIDTH_STEPS.find((w) => w >= px);
}

export interface WidthRequest {
	fit: Fit;
	/** CSS pixels of the area the pages are shown in. */
	viewportWidth: number;
	viewportHeight: number;
	/** `window.devicePixelRatio`. */
	dpr: number;
	/** How many pages share the width (2 for a spread). */
	across: number;
	zoom: number;
	/** Width over height of a typical page, to turn a height into a width (default 0.7). */
	aspect?: number;
	/** The widest a page is shown (CSS px), e.g. in a webtoon. */
	maxCssWidth?: number;
	/** 2 when a half of the page is shown at a time: the page is then asked for twice as wide. */
	halves?: number;
}

/**
 * The `?width=` to request: enough pixels for the page on this screen (device pixel ratio aware),
 * rounded up to a step. `undefined` means the original image (fit "original", or a screen so
 * large that no step is enough).
 */
export function requestWidth(r: WidthRequest): number | undefined {
	if (r.fit === 'original') return undefined;
	const dpr = Math.min(3, Math.max(1, Number.isFinite(r.dpr) ? r.dpr : 1));
	const across = Math.max(1, r.across);
	const share = r.viewportWidth / across;
	const halves = r.halves ?? 1;
	const aspect = r.aspect === undefined ? 0.7 : r.aspect / halves;
	let css = r.fit === 'height' ? Math.min(share, r.viewportHeight * aspect) : share;
	if (r.maxCssWidth !== undefined) css = Math.min(css, r.maxCssWidth);
	return bucketWidth(css * r.zoom * dpr * halves);
}

/**
 * The pages (0-based) to fetch ahead while `current` is shown: the next `ahead` pages after it in
 * reading order first, then up to `behind` before it (turning back is rarer).
 */
export function preloadPages(
	spreads: number[][],
	current: number,
	ahead = 3,
	behind = 1
): number[] {
	const here = spreads[current];
	if (!here) return [];
	// The pages there are to turn through: not all numbers, when some are hidden.
	const order = [...new Set(spreads.flat())];
	const first = order.indexOf(here[0]);
	const last = order.indexOf(here[here.length - 1]);
	return [
		...order.slice(last + 1, last + 1 + ahead),
		...order.slice(Math.max(0, first - behind), first).reverse()
	];
}

/**
 * Keeps the images being preloaded alive (a detached `Image` that nothing refers to can be
 * dropped, and its download with it) and remembers the last `limit` of them. `create` starts a
 * download for a URL.
 */
export class PreloadCache<T> {
	readonly #items: { url: string; value: T }[] = [];
	readonly #limit: number;
	readonly #create: (url: string) => T;

	constructor(limit: number, create: (url: string) => T) {
		this.#limit = Math.max(1, limit);
		this.#create = create;
	}

	/** Start loading `url` unless it is already; true if a download started. */
	add(url: string): boolean {
		if (this.#items.some((i) => i.url === url)) return false;
		this.#items.push({ url, value: this.#create(url) });
		while (this.#items.length > this.#limit) this.#items.shift();
		return true;
	}

	get size(): number {
		return this.#items.length;
	}

	clear(): void {
		this.#items.length = 0;
	}
}

// --- webtoon -------------------------------------------------------------------------------------

/** Where in the viewport the "current" page is read: the page under this fraction from the top. */
export const WEBTOON_READ_LINE = 0.4;

/**
 * The page in view in a continuous scroll of `count` pages. `top` and `height` give a page's offset and
 * height inside the scroll content; the browser is asked for those of a few pages only, as this runs
 * with every frame of a scroll. The page under the reading line (40% down the viewport) is the
 * current one; at the very top it is the first and when the end of the last page is visible, the
 * last.
 */
export function visiblePage(
	count: number,
	top: (page: number) => number,
	height: (page: number) => number,
	scrollTop: number,
	viewportHeight: number
): number {
	if (count === 0) return 0;
	if (scrollTop <= 0) return 0;
	const last = count - 1;
	if (scrollTop + viewportHeight >= top(last) + height(last) - 1) return last;
	const line = scrollTop + viewportHeight * WEBTOON_READ_LINE;
	let lo = 0;
	let hi = last;
	while (lo < hi) {
		const mid = (lo + hi + 1) >> 1;
		if (top(mid) <= line) lo = mid;
		else hi = mid - 1;
	}
	return lo;
}

/** The CSS `aspect-ratio` of a page whose size is known, so a lazy image keeps its place. */
export function aspectRatioOf(dims: PageDims | undefined): string | null {
	const w = dims?.width;
	const h = dims?.height;
	if (typeof w !== 'number' || typeof h !== 'number' || !(w > 0) || !(h > 0)) return null;
	return `${w} / ${h}`;
}

// --- settings (remembered per series) ------------------------------------------------------------

export interface ComicSettings {
	mode: ModeSetting;
	fit: Fit;
	direction: DirectionSetting;
	/** In double-page mode, page 1 stands alone. */
	coverAlone: boolean;
	/** Borders of one even colour are not shown (paged modes). */
	cutMargins: boolean;
	/** A wide page is read as two halves when one page is shown at a time. */
	splitWide: boolean;
	/** In percent, 100 as the page is. */
	brightness: number;
	/** Less blue, for the evening: 0 to 100. */
	warmth: number;
	grey: boolean;
	/** The pages that were hidden are shown again, marked (ADR 0039 slice 13). */
	showHidden: boolean;
}

export const BRIGHTNESS_MIN = 25;
export const BRIGHTNESS_MAX = 150;

export const DEFAULT_COMIC_SETTINGS: ComicSettings = {
	mode: 'auto',
	fit: 'height',
	direction: 'auto',
	coverAlone: true,
	cutMargins: false,
	splitWide: false,
	brightness: 100,
	warmth: 0,
	grey: false,
	showHidden: false
};

const STORAGE_KEY = 'moreader.comic.settings';
const MAX_SCOPES = 200;

function percentBetween(value: unknown, min: number, max: number, fallback: number): number {
	return typeof value === 'number' && Number.isFinite(value)
		? Math.round(Math.min(max, Math.max(min, value)))
		: fallback;
}

export function normalizeComicSettings(raw: unknown): ComicSettings {
	const o = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<string, unknown>;
	const d = DEFAULT_COMIC_SETTINGS;
	return {
		mode:
			o.mode === 'single' || o.mode === 'double' || o.mode === 'webtoon' || o.mode === 'auto'
				? o.mode
				: d.mode,
		fit: o.fit === 'width' || o.fit === 'original' || o.fit === 'height' ? o.fit : d.fit,
		direction: o.direction === 'ltr' || o.direction === 'rtl' ? o.direction : d.direction,
		coverAlone: typeof o.coverAlone === 'boolean' ? o.coverAlone : d.coverAlone,
		cutMargins: typeof o.cutMargins === 'boolean' ? o.cutMargins : d.cutMargins,
		splitWide: typeof o.splitWide === 'boolean' ? o.splitWide : d.splitWide,
		brightness: percentBetween(o.brightness, BRIGHTNESS_MIN, BRIGHTNESS_MAX, d.brightness),
		warmth: percentBetween(o.warmth, 0, 100, d.warmth),
		grey: typeof o.grey === 'boolean' ? o.grey : d.grey,
		showHidden: typeof o.showHidden === 'boolean' ? o.showHidden : d.showHidden
	};
}

/** The key settings are remembered under: the series if the work has one, else the work. */
export function settingsScope(workId: number, seriesId?: number | null): string {
	return typeof seriesId === 'number' ? `series:${seriesId}` : `work:${workId}`;
}

interface Stored {
	/** What "Use for all comics" chose. */
	defaults?: unknown;
	/** Before there was a default: the settings used last anywhere, which was what a new series got. */
	last?: unknown;
	scopes?: Record<string, unknown>;
}

function readStored(storage: Pick<Storage, 'getItem'> | null): Stored {
	try {
		const text = storage?.getItem(STORAGE_KEY);
		const parsed: unknown = text ? JSON.parse(text) : null;
		if (typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed)) {
			return parsed as Stored;
		}
	} catch {
		// unreadable or no storage: defaults
	}
	return {};
}

/**
 * The settings for a series (or work): its own if it has any, else the default for all comics (what was
 * chosen before there was one stays it), else the built-in ones. With a default, a book that says how it is
 * read keeps that. Never throws.
 */
export function loadComicSettings(
	storage: Pick<Storage, 'getItem'> | null,
	scope: string,
	workDirection: WorkDirection | null = null
): ComicSettings {
	const stored = readStored(storage);
	if (stored.scopes && Object.hasOwn(stored.scopes, scope)) {
		return normalizeComicSettings(stored.scopes[scope]);
	}
	const all = normalizeComicSettings(stored.defaults ?? stored.last);
	if (workDirection) all.direction = 'auto';
	if (workDirection === 'webtoon') all.mode = 'auto';
	return all;
}

function writeStored(
	storage: Pick<Storage, 'getItem' | 'setItem'> | null,
	change: (stored: Stored) => void
): void {
	try {
		if (!storage) return;
		const { last, ...stored } = readStored(storage);
		if (stored.defaults === undefined && last !== undefined) stored.defaults = last;
		change(stored);
		storage.setItem(STORAGE_KEY, JSON.stringify(stored));
	} catch {
		// private mode or a full disk: the settings last for this visit
	}
}

/** Remember the settings for this scope. Never throws. */
export function saveComicSettings(
	storage: Pick<Storage, 'getItem' | 'setItem'> | null,
	scope: string,
	settings: ComicSettings
): void {
	writeStored(storage, (stored) => {
		const scopes: Record<string, unknown> = { ...(stored.scopes ?? {}) };
		delete scopes[scope]; // re-insert: the most recently used scope goes last
		scopes[scope] = settings;
		const keys = Object.keys(scopes);
		for (const old of keys.slice(0, Math.max(0, keys.length - MAX_SCOPES))) delete scopes[old];
		stored.scopes = scopes;
	});
}

/** "Use for all comics": what series without settings of their own start with. Never throws. */
export function saveDefaultComicSettings(
	storage: Pick<Storage, 'getItem' | 'setItem'> | null,
	settings: ComicSettings
): void {
	writeStored(storage, (stored) => {
		stored.defaults = settings;
	});
}

/** The direction in use: the reader's own choice, else what the work says. */
export function effectiveDirection(
	setting: DirectionSetting,
	workDirection: WorkDirection | null | undefined
): Direction {
	if (setting !== 'auto') return setting;
	return workDirection === 'rtl' ? 'rtl' : 'ltr';
}

/** Wide screens in landscape show spreads. */
export const DOUBLE_MIN_WIDTH = 900;

/** The mode in use: the reader's own choice; `auto` is webtoon for a webtoon, a spread on a wide screen. */
export function effectiveMode(
	setting: ModeSetting,
	workDirection: WorkDirection | null | undefined,
	viewportWidth: number,
	viewportHeight: number
): ReaderMode {
	if (setting !== 'auto') return setting;
	if (workDirection === 'webtoon') return 'webtoon';
	return viewportWidth >= DOUBLE_MIN_WIDTH && viewportWidth > viewportHeight ? 'double' : 'single';
}

// --- the saved position --------------------------------------------------------------------------

export const COMIC_TYPE = 'comic';

/** What `PUT /items/{id}/progress` stores in `locator` for a comic (ADR 0012). `page` is 1-based. */
export type ComicLocator = { type: 'comic'; page: number; pages: number };

/** The locator for page `page` (1-based, clamped) of `pages`. */
export function comicLocator(page: number, pages: number): ComicLocator {
	const total = Math.max(1, Math.floor(pages));
	const p = Math.min(total, Math.max(1, Math.floor(page)));
	return { type: COMIC_TYPE, page: p, pages: total };
}

/** Accept a locator from the server (or another client) as a comic position, or null. */
export function parseComicLocator(value: unknown): { page: number; pages: number | null } | null {
	if (typeof value !== 'object' || value === null || Array.isArray(value)) return null;
	const v = value as Record<string, unknown>;
	if (v.type !== undefined && v.type !== COMIC_TYPE) return null;
	if (typeof v.page !== 'number' || !Number.isFinite(v.page) || v.page < 1) return null;
	const pages =
		typeof v.pages === 'number' && Number.isFinite(v.pages) && v.pages >= 1
			? Math.floor(v.pages)
			: null;
	return { page: Math.floor(v.page), pages };
}

/** The 0-based position to open for a stored locator in a comic of `count` pages, or null. */
export function comicStartIndex(value: unknown, count: number): number | null {
	const parsed = parseComicLocator(value);
	if (!parsed || count <= 0) return null;
	return Math.min(count, parsed.page) - 1;
}

/** The percent stored for being on page `page` (1-based) of `pages`: the last page is 100. */
export function comicPercent(page: number, pages: number): number {
	return pages <= 0 ? 0 : percentOf(clampUnit(page / pages));
}
