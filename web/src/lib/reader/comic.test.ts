import { describe, expect, it } from 'vitest';
import {
	DEFAULT_COMIC_SETTINGS,
	PreloadCache,
	WIDTH_STEPS,
	aspectRatioOf,
	bucketWidth,
	buildSpreads,
	clampZoom,
	comicKeyAction,
	comicLocator,
	comicPercent,
	comicStartIndex,
	effectiveDirection,
	effectiveMode,
	isLandscape,
	loadComicSettings,
	normalizeComicSettings,
	parseComicLocator,
	pinchZoom,
	preloadPages,
	requestWidth,
	saveComicSettings,
	saveDefaultComicSettings,
	screenOrder,
	settingsScope,
	spreadIndexOf,
	stepSpread,
	stepZoom,
	swipeAction,
	visiblePage,
	wheelZoom
} from './comic';

describe('spreads', () => {
	it('shows every page alone in single mode', () => {
		expect(buildSpreads(3, { double: false })).toEqual([[0], [1], [2]]);
	});

	it('puts the cover alone, then pairs the rest', () => {
		expect(buildSpreads(6, { double: true })).toEqual([[0], [1, 2], [3, 4], [5]]);
		expect(buildSpreads(5, { double: true })).toEqual([[0], [1, 2], [3, 4]]);
	});

	it('pairs from the first page when the cover is not alone', () => {
		expect(buildSpreads(5, { double: true, coverAlone: false })).toEqual([[0, 1], [2, 3], [4]]);
	});

	it('keeps a landscape page alone and starts pairing again after it', () => {
		const wide = new Set([2]);
		expect(buildSpreads(7, { double: true, isWide: (i) => wide.has(i) })).toEqual([
			[0],
			[1],
			[2],
			[3, 4],
			[5, 6]
		]);
	});

	it('does not pair a page with a landscape page after it', () => {
		const wide = new Set([2]);
		expect(buildSpreads(4, { double: true, isWide: (i) => wide.has(i) })).toEqual([
			[0],
			[1],
			[2],
			[3]
		]);
	});

	it('handles empty and one-page comics', () => {
		expect(buildSpreads(0, { double: true })).toEqual([]);
		expect(buildSpreads(1, { double: true })).toEqual([[0]]);
	});

	it('knows landscape pages only when both sizes are known', () => {
		expect(isLandscape({ width: 2000, height: 1000 })).toBe(true);
		expect(isLandscape({ width: 1000, height: 2000 })).toBe(false);
		expect(isLandscape({ width: 2000, height: null })).toBe(false);
		expect(isLandscape(undefined)).toBe(false);
	});

	it('finds the spread of a page and clamps', () => {
		const spreads = buildSpreads(6, { double: true });
		expect(spreadIndexOf(spreads, 0)).toBe(0);
		expect(spreadIndexOf(spreads, 2)).toBe(1);
		expect(spreadIndexOf(spreads, 5)).toBe(3);
		expect(spreadIndexOf(spreads, 99)).toBe(3);
		expect(spreadIndexOf(spreads, -4)).toBe(0);
		expect(spreadIndexOf([], 3)).toBe(0);
	});

	it('flips the on-screen order of a spread for right-to-left', () => {
		expect(screenOrder([3, 4], 'ltr')).toEqual([3, 4]);
		expect(screenOrder([3, 4], 'rtl')).toEqual([4, 3]);
		expect(screenOrder([0], 'rtl')).toEqual([0]);
	});
});

describe('stepping', () => {
	it('moves one spread and reports the ends', () => {
		expect(stepSpread(0, 4, 'next')).toEqual({ index: 1, edge: null });
		expect(stepSpread(3, 4, 'next')).toEqual({ index: 3, edge: 'end' });
		expect(stepSpread(2, 4, 'prev')).toEqual({ index: 1, edge: null });
		expect(stepSpread(0, 4, 'prev')).toEqual({ index: 0, edge: 'start' });
		expect(stepSpread(0, 0, 'next')).toEqual({ index: 0, edge: null });
	});
});

describe('keys', () => {
	it('follows the arrows left to right', () => {
		expect(comicKeyAction('ArrowRight', { rtl: false })).toBe('next');
		expect(comicKeyAction('ArrowLeft', { rtl: false })).toBe('prev');
	});

	it('flips only the arrows for right-to-left', () => {
		expect(comicKeyAction('ArrowRight', { rtl: true })).toBe('prev');
		expect(comicKeyAction('ArrowLeft', { rtl: true })).toBe('next');
		expect(comicKeyAction('PageDown', { rtl: true })).toBe('next');
		expect(comicKeyAction('PageUp', { rtl: true })).toBe('prev');
		expect(comicKeyAction(' ', { rtl: true })).toBe('next');
	});

	it('goes back with Shift+Space and jumps with Home and End', () => {
		expect(comicKeyAction(' ', { rtl: false, shift: true })).toBe('prev');
		expect(comicKeyAction('Home', { rtl: true })).toBe('first');
		expect(comicKeyAction('End', { rtl: false })).toBe('last');
	});

	it('leaves scrolling keys to the browser in a webtoon', () => {
		expect(comicKeyAction('ArrowRight', { rtl: false, webtoon: true })).toBeNull();
		expect(comicKeyAction(' ', { rtl: false, webtoon: true })).toBeNull();
		expect(comicKeyAction('Home', { rtl: false, webtoon: true })).toBe('first');
	});

	it('ignores other keys', () => {
		expect(comicKeyAction('a', { rtl: false })).toBeNull();
	});
});

describe('swipes', () => {
	it('turns forward when the page is dragged to the left in a left-to-right book', () => {
		expect(swipeAction(-120, 10, false)).toBe('next');
		expect(swipeAction(120, 10, false)).toBe('prev');
	});

	it('is the other way round for right-to-left', () => {
		expect(swipeAction(-120, 10, true)).toBe('prev');
		expect(swipeAction(120, 10, true)).toBe('next');
	});

	it('ignores short and mostly vertical moves', () => {
		expect(swipeAction(-30, 0, false)).toBeNull();
		expect(swipeAction(-100, 90, false)).toBeNull();
		expect(swipeAction(0, 200, false)).toBeNull();
	});
});

describe('zoom', () => {
	it('stays between 1 and 4', () => {
		expect(clampZoom(0.2)).toBe(1);
		expect(clampZoom(9)).toBe(4);
		expect(clampZoom(NaN)).toBe(1);
		expect(clampZoom(1.234)).toBe(1.23);
	});

	it('follows the distance between two fingers', () => {
		expect(pinchZoom(1, 100, 200)).toBe(2);
		expect(pinchZoom(2, 200, 100)).toBe(1);
		expect(pinchZoom(2, 100, 1000)).toBe(4);
		expect(pinchZoom(1.5, 0, 50)).toBe(1.5);
	});

	it('zooms in when ctrl+wheel goes up', () => {
		expect(wheelZoom(1, -100)).toBeGreaterThan(1);
		expect(wheelZoom(2, 100)).toBeLessThan(2);
		expect(wheelZoom(1, 100)).toBe(1);
	});

	it('steps in quarters', () => {
		expect(stepZoom(1, 1)).toBe(1.25);
		expect(stepZoom(1, -1)).toBe(1);
		expect(stepZoom(3.9, 1)).toBe(4);
	});
});

describe('image widths', () => {
	const base = { viewportWidth: 800, viewportHeight: 1000, dpr: 1, across: 1, zoom: 1 };

	it('rounds up to a step', () => {
		expect(bucketWidth(100)).toBe(WIDTH_STEPS[0]);
		expect(bucketWidth(800)).toBe(800);
		expect(bucketWidth(801)).toBe(1024);
		expect(bucketWidth(99999)).toBeUndefined();
		expect(bucketWidth(NaN)).toBe(WIDTH_STEPS[0]);
	});

	it('asks for the pixels the screen shows, with the device pixel ratio', () => {
		expect(requestWidth({ ...base, fit: 'width' })).toBe(800);
		expect(requestWidth({ ...base, fit: 'width', dpr: 2 })).toBe(1600);
		expect(requestWidth({ ...base, fit: 'width', dpr: 9 })).toBe(2560); // capped at 3x: 2400
	});

	it('shares the width between the pages of a spread', () => {
		expect(requestWidth({ ...base, viewportWidth: 1600, across: 2, fit: 'width' })).toBe(800);
	});

	it('asks for more when zoomed', () => {
		expect(requestWidth({ ...base, fit: 'width', zoom: 2 })).toBe(1600);
	});

	it('fits the height with a typical page shape', () => {
		// 1000 px high * 0.7 = 700 px wide -> the 800 step
		expect(requestWidth({ ...base, fit: 'height' })).toBe(800);
		// 400 * 0.7 = 280 -> 320
		expect(requestWidth({ ...base, fit: 'height', viewportHeight: 400 })).toBe(320);
		// 1000 * 0.5 = 500 -> 640
		expect(requestWidth({ ...base, fit: 'height', aspect: 0.5 })).toBe(640);
	});

	it('asks for the original at fit "original", or when no step is big enough', () => {
		expect(requestWidth({ ...base, fit: 'original' })).toBeUndefined();
		expect(requestWidth({ ...base, fit: 'width', viewportWidth: 5000, dpr: 3 })).toBeUndefined();
	});

	it('caps the width of a webtoon column', () => {
		expect(requestWidth({ ...base, viewportWidth: 2000, fit: 'width', maxCssWidth: 900 })).toBe(
			1024
		);
	});
});

describe('preloading', () => {
	const single = buildSpreads(10, { double: false });
	const double = buildSpreads(10, { double: true });

	it('fetches the next three pages, then one behind', () => {
		expect(preloadPages(single, 4)).toEqual([5, 6, 7, 3]);
	});

	it('counts pages, not spreads, after the current spread', () => {
		// spread 1 = pages 1,2: ahead is 3,4,5; behind is 0
		expect(preloadPages(double, 1)).toEqual([3, 4, 5, 0]);
	});

	it('stops at the ends', () => {
		expect(preloadPages(single, 0)).toEqual([1, 2, 3]);
		expect(preloadPages(single, 9)).toEqual([8]);
		expect(preloadPages(single, 8)).toEqual([9, 7]);
		expect(preloadPages([], 0)).toEqual([]);
		expect(preloadPages(single, 99)).toEqual([]);
	});

	it('takes its window as arguments', () => {
		expect(preloadPages(single, 4, 1, 0)).toEqual([5]);
	});

	it('keeps a bounded set of downloads and starts each URL once', () => {
		const started: string[] = [];
		const cache = new PreloadCache<string>(2, (url) => {
			started.push(url);
			return url;
		});
		expect(cache.add('a')).toBe(true);
		expect(cache.add('a')).toBe(false);
		cache.add('b');
		cache.add('c');
		expect(cache.size).toBe(2);
		expect(cache.add('a')).toBe(true); // forgotten, loaded again
		expect(started).toEqual(['a', 'b', 'c', 'a']);
		cache.clear();
		expect(cache.size).toBe(0);
	});
});

describe('webtoon: the page in view', () => {
	// five pages of 1000 px, one after the other
	const tops = [0, 1000, 2000, 3000, 4000];
	const heights = [1000, 1000, 1000, 1000, 1000];
	const view = 800;

	const at = (t: number[], h: number[], scrollTop: number, viewport: number) =>
		visiblePage(
			t.length,
			(i) => t[i],
			(i) => h[i],
			scrollTop,
			viewport
		);

	it('is the first page at the top', () => {
		expect(at(tops, heights, 0, view)).toBe(0);
		expect(at(tops, heights, -20, view)).toBe(0);
	});

	it('is the page under the reading line, 40% down the screen', () => {
		// scrollTop 700: line at 700 + 320 = 1020 -> page 1
		expect(at(tops, heights, 700, view)).toBe(1);
		// scrollTop 600: line at 920 -> still page 0
		expect(at(tops, heights, 600, view)).toBe(0);
		expect(at(tops, heights, 2000, view)).toBe(2);
	});

	it('is the last page when the end is in view', () => {
		expect(at(tops, heights, 4200, view)).toBe(4);
		expect(at(tops, heights, 5000 - view, view)).toBe(4);
	});

	it('works with pages of different heights', () => {
		const t = [0, 300, 2300];
		const h = [300, 2000, 500];
		expect(at(t, h, 20, 600)).toBe(0); // line at 260
		expect(at(t, h, 100, 600)).toBe(1); // line at 340
		expect(at(t, h, 1500, 600)).toBe(1);
		expect(at(t, h, 2100, 600)).toBe(2);
	});

	it('copes with no pages', () => {
		expect(at([], [], 100, 800)).toBe(0);
	});

	it('asks for the place of a few pages only, however long the strip is', () => {
		let asked = 0;
		const top = (i: number) => {
			asked += 1;
			return i * 1000;
		};
		expect(visiblePage(800, top, () => 1000, 400_000, view)).toBe(400);
		expect(asked).toBeLessThan(15);
	});

	it('gives a placeholder the shape of the page', () => {
		expect(aspectRatioOf({ width: 800, height: 1200 })).toBe('800 / 1200');
		expect(aspectRatioOf({ width: 800, height: null })).toBeNull();
		expect(aspectRatioOf({ width: 0, height: 10 })).toBeNull();
		expect(aspectRatioOf(undefined)).toBeNull();
	});
});

describe('settings', () => {
	function memory(initial: Record<string, string> = {}) {
		const data = { ...initial };
		return {
			data,
			getItem: (k: string) => data[k] ?? null,
			setItem: (k: string, v: string) => void (data[k] = v)
		};
	}

	it('normalises anything', () => {
		expect(normalizeComicSettings(null)).toEqual(DEFAULT_COMIC_SETTINGS);
		expect(
			normalizeComicSettings({ mode: 'bogus', fit: 7, direction: 'x', coverAlone: 'no' })
		).toEqual(DEFAULT_COMIC_SETTINGS);
		expect(
			normalizeComicSettings({ mode: 'webtoon', fit: 'width', direction: 'rtl', coverAlone: false })
		).toEqual({
			...DEFAULT_COMIC_SETTINGS,
			mode: 'webtoon',
			fit: 'width',
			direction: 'rtl',
			coverAlone: false
		});
		expect(normalizeComicSettings({ brightness: 900, warmth: -3, grey: 1 })).toEqual({
			...DEFAULT_COMIC_SETTINGS,
			brightness: 150,
			warmth: 0
		});
	});

	const a = { ...DEFAULT_COMIC_SETTINGS, direction: 'rtl' as const, mode: 'double' as const };
	const b = { ...DEFAULT_COMIC_SETTINGS, fit: 'width' as const, cutMargins: true };

	it('remembers settings per series, and gives the others the default for all comics', () => {
		const storage = memory();
		saveComicSettings(storage, settingsScope(1, 10), a);
		saveComicSettings(storage, settingsScope(2, 20), b);
		expect(loadComicSettings(storage, 'series:10')).toEqual(a);
		expect(loadComicSettings(storage, 'series:20')).toEqual(b);
		expect(loadComicSettings(storage, 'series:30')).toEqual(DEFAULT_COMIC_SETTINGS);
		saveDefaultComicSettings(storage, b);
		expect(loadComicSettings(storage, 'series:30')).toEqual(b);
		expect(loadComicSettings(storage, 'series:10')).toEqual(a);
		// what is changed later for a series does not become the default
		saveComicSettings(storage, 'series:40', a);
		expect(loadComicSettings(storage, 'series:30')).toEqual(b);
	});

	it('keeps what was used last before there was a default as the default', () => {
		const storage = memory({ 'moreader.comic.settings': JSON.stringify({ last: b, scopes: {} }) });
		expect(loadComicSettings(storage, 'series:1')).toEqual(b);
		saveComicSettings(storage, 'series:1', a);
		expect(loadComicSettings(storage, 'series:2')).toEqual(b);
	});

	it('lets a book that says how it is read keep that under the default', () => {
		const storage = memory();
		saveDefaultComicSettings(storage, a);
		expect(loadComicSettings(storage, 'series:1', null).direction).toBe('rtl');
		expect(loadComicSettings(storage, 'series:1', 'ltr')).toEqual({ ...a, direction: 'auto' });
		expect(loadComicSettings(storage, 'series:1', 'webtoon').mode).toBe('auto');
	});

	it('uses the work when it has no series', () => {
		expect(settingsScope(5, 12)).toBe('series:12');
		expect(settingsScope(5, null)).toBe('work:5');
		expect(settingsScope(5)).toBe('work:5');
	});

	it('survives broken, missing and refusing storage', () => {
		expect(loadComicSettings(null, 'series:1')).toEqual(DEFAULT_COMIC_SETTINGS);
		expect(loadComicSettings(memory({ 'moreader.comic.settings': '{oops' }), 'x')).toEqual(
			DEFAULT_COMIC_SETTINGS
		);
		expect(() =>
			saveComicSettings(
				{
					getItem: () => null,
					setItem: () => {
						throw new Error('quota');
					}
				},
				'x',
				DEFAULT_COMIC_SETTINGS
			)
		).not.toThrow();
		expect(() => saveComicSettings(null, 'x', DEFAULT_COMIC_SETTINGS)).not.toThrow();
	});

	it('does not read a prototype key as a scope', () => {
		const storage = memory();
		saveComicSettings(storage, 'series:1', { ...DEFAULT_COMIC_SETTINGS, fit: 'width' });
		// not something inherited from the prototype
		expect(loadComicSettings(storage, 'constructor')).toEqual(DEFAULT_COMIC_SETTINGS);
	});

	it('forgets the oldest scopes beyond 200', () => {
		const storage = memory();
		for (let i = 0; i < 205; i += 1)
			saveComicSettings(storage, `series:${i}`, DEFAULT_COMIC_SETTINGS);
		const stored = JSON.parse(storage.data['moreader.comic.settings']);
		expect(Object.keys(stored.scopes)).toHaveLength(200);
		expect(stored.scopes['series:0']).toBeUndefined();
		expect(stored.scopes['series:204']).toBeDefined();
	});
});

describe('direction and mode in use', () => {
	it('takes the direction from the work unless the reader chose one', () => {
		expect(effectiveDirection('auto', 'rtl')).toBe('rtl');
		expect(effectiveDirection('auto', 'ltr')).toBe('ltr');
		expect(effectiveDirection('auto', 'webtoon')).toBe('ltr');
		expect(effectiveDirection('auto', null)).toBe('ltr');
		expect(effectiveDirection('ltr', 'rtl')).toBe('ltr');
		expect(effectiveDirection('rtl', undefined)).toBe('rtl');
	});

	it('shows spreads on wide landscape screens and single pages elsewhere', () => {
		expect(effectiveMode('auto', 'ltr', 1400, 800)).toBe('double');
		expect(effectiveMode('auto', 'ltr', 800, 1200)).toBe('single'); // portrait tablet
		expect(effectiveMode('auto', 'ltr', 700, 400)).toBe('single'); // phone landscape
		expect(effectiveMode('auto', null, 0, 0)).toBe('single');
	});

	it('opens a webtoon as a webtoon, but obeys an explicit choice', () => {
		expect(effectiveMode('auto', 'webtoon', 1400, 800)).toBe('webtoon');
		expect(effectiveMode('single', 'webtoon', 1400, 800)).toBe('single');
		expect(effectiveMode('webtoon', 'ltr', 400, 800)).toBe('webtoon');
	});
});

describe('the saved position', () => {
	it('writes a 1-based page and the page count', () => {
		expect(comicLocator(3, 40)).toEqual({ type: 'comic', page: 3, pages: 40 });
		expect(comicLocator(0, 40).page).toBe(1);
		expect(comicLocator(99, 40).page).toBe(40);
		expect(comicLocator(2.9, 10).page).toBe(2);
		expect(comicLocator(1, 0)).toEqual({ type: 'comic', page: 1, pages: 1 });
	});

	it('is 100 percent on the last page', () => {
		expect(comicPercent(20, 40)).toBe(50);
		expect(comicPercent(40, 40)).toBe(100);
		expect(comicPercent(1, 3)).toBe(33.33);
		expect(comicPercent(1, 0)).toBe(0);
	});

	it('reads it back', () => {
		expect(parseComicLocator({ type: 'comic', page: 7, pages: 40 })).toEqual({
			page: 7,
			pages: 40
		});
		expect(parseComicLocator({ page: 7 })).toEqual({ page: 7, pages: null });
		expect(parseComicLocator(comicLocator(5, 9))).toEqual({ page: 5, pages: 9 });
	});

	it('refuses what is not a comic position', () => {
		expect(parseComicLocator(null)).toBeNull();
		expect(parseComicLocator([])).toBeNull();
		expect(parseComicLocator({ type: 'comic', page: 0 })).toBeNull();
		expect(parseComicLocator({ type: 'comic', page: 'x' })).toBeNull();
		expect(parseComicLocator({ href: 'ch1.xhtml', locations: { position: 3 } })).toBeNull();
		expect(parseComicLocator({ type: 'application/pdf', page: 3 })).toBeNull();
	});

	it('finds the page to open, whatever the comic length is now', () => {
		expect(comicStartIndex({ type: 'comic', page: 7, pages: 40 }, 40)).toBe(6);
		expect(comicStartIndex({ type: 'comic', page: 70, pages: 80 }, 40)).toBe(39); // replaced by a shorter file
		expect(comicStartIndex({ type: 'comic', page: 1 }, 40)).toBe(0);
		expect(comicStartIndex({ audio: true }, 40)).toBeNull();
		expect(comicStartIndex({ type: 'comic', page: 3 }, 0)).toBeNull();
	});
});
