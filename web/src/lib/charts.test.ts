import { describe, expect, it } from 'vitest';
import { bands, labelEvery, linearScale, maxTotal, niceMax, niceTicks, stack } from './charts';

describe('niceMax', () => {
	it('rounds up to 1, 2, 5 times a power of ten', () => {
		expect(niceMax(0)).toBe(1);
		expect(niceMax(1)).toBe(1);
		expect(niceMax(3)).toBe(5);
		expect(niceMax(5)).toBe(5);
		expect(niceMax(6)).toBe(10);
		expect(niceMax(13)).toBe(20);
		expect(niceMax(21)).toBe(50);
		expect(niceMax(101)).toBe(200);
		expect(niceMax(Number.NaN)).toBe(1);
	});
});

describe('niceTicks', () => {
	it('starts at zero and counts in whole numbers', () => {
		expect(niceTicks(0)).toEqual([0, 1]);
		expect(niceTicks(1)).toEqual([0, 1]);
		expect(niceTicks(3)).toEqual([0, 1, 2, 3]);
		expect(niceTicks(4)).toEqual([0, 1, 2, 3, 4]);
	});

	it('uses bigger steps for bigger numbers and covers the maximum', () => {
		expect(niceTicks(10)).toEqual([0, 5, 10]);
		expect(niceTicks(17)).toEqual([0, 5, 10, 15, 20]);
		expect(niceTicks(100)).toEqual([0, 50, 100]);
		for (const max of [1, 2, 7, 9, 23, 48, 99, 120, 1000]) {
			const ticks = niceTicks(max);
			expect(ticks[0]).toBe(0);
			expect(ticks.at(-1)!).toBeGreaterThanOrEqual(max);
			expect(ticks.length).toBeLessThanOrEqual(6);
			expect(ticks.every(Number.isInteger)).toBe(true);
		}
	});
});

describe('linearScale', () => {
	it('maps zero to zero and the maximum to the range', () => {
		const s = linearScale(10, 200);
		expect(s(0)).toBe(0);
		expect(s(5)).toBe(100);
		expect(s(10)).toBe(200);
		expect(s(-3)).toBe(0);
	});

	it('does not divide by zero', () => {
		expect(linearScale(0, 100)(5)).toBe(0);
	});
});

describe('bands', () => {
	it('splits the width and centres the bars', () => {
		const b = bands(4, 400, 0.5, 1000);
		expect(b).toHaveLength(4);
		expect(b[0]).toEqual({ start: 0, x: 25, barWidth: 50, center: 50 });
		expect(b[3].center).toBe(350);
	});

	it('caps the bar width', () => {
		expect(bands(2, 1000, 0.9, 40)[0].barWidth).toBe(40);
	});

	it('handles nothing', () => {
		expect(bands(0, 100)).toEqual([]);
		expect(bands(3, 0)).toEqual([]);
	});
});

describe('stack', () => {
	it('stacks from the bottom and leaves out zeros', () => {
		const segments = stack([2, 0, 3], 10, 100);
		expect(segments).toEqual([
			{ series: 0, value: 2, y: 80, height: 20 },
			{ series: 2, value: 3, y: 50, height: 30 }
		]);
	});

	it('is empty for empty columns', () => {
		expect(stack([0, 0], 5, 100)).toEqual([]);
	});
});

describe('labelEvery and maxTotal', () => {
	it('skips labels when slots are narrow', () => {
		expect(labelEvery(50, 30)).toBe(1);
		expect(labelEvery(20, 30)).toBe(2);
		expect(labelEvery(8, 30)).toBe(4);
		expect(labelEvery(0, 30)).toBe(1);
	});

	it('finds the tallest stack', () => {
		expect(maxTotal([[1, 2], [4], [0, 0]])).toBe(4);
		expect(maxTotal([])).toBe(0);
	});
});
