import { describe, expect, it } from 'vitest';
import table from '../../../../fixtures/comic-view.json';
import { buildSpreads, halfOf } from './comic';
import {
	findContent,
	fitView,
	halfBox,
	isInSecondHalf,
	isWide,
	mayFetchAhead,
	PageLooks,
	toneFilter,
	toShown,
	toWhole,
	WHOLE,
	type PageBox
} from './pageView';
import { NextVolume } from './pageList';

const box = ([x, y, w, h]: number[]): PageBox => ({ x, y, w, h });

function near(actual: PageBox | null, expected: PageBox) {
	expect(actual).not.toBeNull();
	for (const key of ['x', 'y', 'w', 'h'] as const)
		expect(actual![key]).toBeCloseTo(expected[key], 3);
}

/** The page of a case, as the Android test paints it. */
function pixels(c: (typeof table.borders)[number]): Uint8ClampedArray {
	const data = new Uint8ClampedArray(c.width * c.height * 4);
	for (let y = 0; y < c.height; y += 1) {
		for (let x = 0; x < c.width; x += 1) {
			let rgb = c.bg;
			for (const p of c.paint) {
				const [px, py, pw, ph] = p.rect;
				if (x >= px && x < px + pw && y >= py && y < py + ph) rgb = p.rgb;
			}
			const off = c.noise === 0 ? 0 : ((x * 7 + y * 13) % (2 * c.noise + 1)) - c.noise;
			data.set([rgb[0] + off, rgb[1] + off, rgb[2] + off, 255], (y * c.width + x) * 4);
		}
	}
	return data;
}

describe('borders', () => {
	it.each(table.borders)('$name', (c) => {
		const [l, t, r, b] = c.cut;
		near(findContent(pixels(c), c.width, c.height), {
			x: l / c.width,
			y: t / c.height,
			w: (c.width - l - r) / c.width,
			h: (c.height - t - b) / c.height
		});
	});
});

describe('wide pages', () => {
	it('are wide from 1.2 times as wide as high', () => {
		for (const [aspect, wide] of table.wide) expect(isWide(aspect as number | null)).toBe(wide);
	});

	it('are split in reading order', () => {
		for (const c of table.halves) near(halfBox(box(c.box), c.second, c.rtl), box(c.half));
	});

	it('are two screens of one page', () => {
		for (const c of table.order) {
			const spreads = buildSpreads(c.count, { double: false, split: (i) => c.wide.includes(i) });
			expect(spreads.map((s, i) => [s[0], halfOf(spreads, i)])).toEqual(c.spreads);
		}
		expect(buildSpreads(2, { double: true, coverAlone: false, split: () => true })).toEqual([
			[0, 1]
		]);
	});
});

describe('places on a page', () => {
	it('are those of the whole page, both ways', () => {
		for (const c of table.coords) {
			const shown = toShown(box(c.rect), box(c.view));
			if (c.shown === null) expect(shown).toBeNull();
			else near(shown, box(c.shown));
		}
		const view = { x: 0.1, y: 0.2, w: 0.4, h: 0.5 };
		const rect = { x: 0.2, y: 0.3, w: 0.1, h: 0.2 };
		near(toWhole(toShown(rect, view)!, view), rect);
		expect(isInSecondHalf({ x: 0.7, y: 0, w: 0.1, h: 0.1 }, WHOLE, false)).toBe(true);
		expect(isInSecondHalf({ x: 0.7, y: 0, w: 0.1, h: 0.1 }, WHOLE, true)).toBe(false);
	});

	it('fits a part of a page as the reader fits a page', () => {
		expect(fitView('width', 400, 800, 1, 1, 0.5, 100)).toEqual({ width: 400, height: 800 });
		expect(fitView('height', 400, 800, 1, 1, 0.25, 100)).toEqual({ width: 200, height: 800 });
		expect(fitView('height', 400, 800, 2, 1, 1, 100)).toEqual({ width: 200, height: 200 });
		expect(fitView('original', 400, 800, 1, 2, 0.5, 100)).toEqual({ width: 200, height: 400 });
	});
});

describe('colours', () => {
	it('are the filter the Android matrix stands for', () => {
		for (const c of table.tones) expect(toneFilter(c.brightness, c.warmth, c.grey)).toBe(c.css);
	});
});

describe('what is looked at and got ahead', () => {
	it('looks at a page once, and again after it failed', async () => {
		let asked = 0;
		const looks = new PageLooks(10, async () => {
			asked += 1;
			if (asked === 1) throw new Error('gone');
			return { aspect: 1, content: WHOLE };
		});
		expect(await looks.get('a', 'u')).toBeNull();
		expect(await looks.get('a', 'u')).not.toBeNull();
		await looks.get('a', 'u');
		expect(asked).toBe(2);
	});

	it('gets the next volume once, not offline or saving data', async () => {
		expect(mayFetchAhead({ onLine: true })).toBe(true);
		expect(mayFetchAhead({ onLine: false })).toBe(false);
		expect(mayFetchAhead({ onLine: true, connection: { saveData: true } })).toBe(false);
		const next = new NextVolume<string>();
		let asked = 0;
		const list = async () => `list ${++asked}`;
		expect(await next.prepare(2, false, list)).toBeNull();
		expect(await next.prepare(2, true, list)).toBe('list 1');
		expect(await next.prepare(2, true, list)).toBeNull();
		expect(next.take(2)).toBe('list 1');
		expect(next.take(2)).toBeNull();
	});
});
