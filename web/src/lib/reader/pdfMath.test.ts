import { describe, expect, it } from 'vitest';
import { clampPage, fitScale, limitScaleToPixels, nextZoom, parsePageInput } from './pdfMath';

describe('pages', () => {
	it('clamps into the book', () => {
		expect(clampPage(0, 10)).toBe(1);
		expect(clampPage(11, 10)).toBe(10);
		expect(clampPage(3.9, 10)).toBe(3);
		expect(clampPage(Number.NaN, 10)).toBe(1);
		expect(clampPage(5, 0)).toBe(1);
	});
	it('parses what a person types', () => {
		expect(parsePageInput(' 12 ', 20)).toBe(12);
		expect(parsePageInput('21', 20)).toBeNull();
		expect(parsePageInput('0', 20)).toBeNull();
		expect(parsePageInput('1e3', 2000)).toBeNull();
		expect(parsePageInput('', 20)).toBeNull();
		expect(parsePageInput('-3', 20)).toBeNull();
	});
});

describe('fitScale', () => {
	// A4 in points, in a 600 x 800 box.
	it('fits the width', () => {
		expect(fitScale(595, 842, 600, 800, 'width', 1)).toBeCloseTo(600 / 595);
	});
	it('fits the whole page', () => {
		expect(fitScale(595, 842, 600, 800, 'page', 1)).toBeCloseTo(800 / 842);
		expect(fitScale(842, 595, 600, 800, 'page', 1)).toBeCloseTo(600 / 842);
	});
	it('uses the zoom when custom', () => {
		expect(fitScale(595, 842, 600, 800, 'custom', 1.5)).toBe(1.5);
	});
	it('does not divide by nothing', () => {
		expect(fitScale(0, 0, 600, 800, 'width', 1)).toBe(1);
		expect(fitScale(595, 842, 0, 0, 'page', 1)).toBe(1);
	});
});

describe('nextZoom', () => {
	it('steps up and down through the levels', () => {
		expect(nextZoom(1, 1)).toBe(1.25);
		expect(nextZoom(1, -1)).toBe(0.75);
		expect(nextZoom(1.1, 1)).toBe(1.25);
		expect(nextZoom(1.1, -1)).toBe(1);
	});
	it('stops at the ends', () => {
		expect(nextZoom(4, 1)).toBe(4);
		expect(nextZoom(0.5, -1)).toBe(0.5);
		expect(nextZoom(9, 1)).toBe(4);
		expect(nextZoom(0.1, -1)).toBe(0.5);
	});
});

describe('limitScaleToPixels', () => {
	it('keeps a normal scale', () => {
		expect(limitScaleToPixels(595, 842, 1.5, 2, 24_000_000)).toBe(1.5);
	});
	it('lowers a huge one so the canvas fits the budget', () => {
		const scale = limitScaleToPixels(595, 842, 8, 2, 24_000_000);
		expect(scale).toBeLessThan(8);
		expect(595 * scale * 2 * (842 * scale * 2)).toBeLessThanOrEqual(24_000_000 + 1);
	});
});
