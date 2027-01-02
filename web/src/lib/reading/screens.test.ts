import { describe, expect, it } from 'vitest';
import { countWords, screenOf, screensLeft } from './screens';

describe('screens', () => {
	it('counts the screens left from a screen share of the chapter', () => {
		// The second chapter is a fifth of the book; ten screens, on the third.
		const screen = screenOf([0, 0.4, 0.6, 1], 1, 0.2, 0.1)!;
		expect(screen.from).toBeCloseTo(0.44);
		expect(screen.to).toBeCloseTo(0.46);
		expect(screensLeft(screen, null)).toEqual({ chapter: 7, book: 27 });
	});

	it('takes the last full screen for a chapter of one screen', () => {
		const screen = screenOf([0, 0.01, 1], 0, 0, 1)!;
		expect(screensLeft(screen, null)).toEqual({ chapter: null, book: null });
		expect(screensLeft(screen, 0.01)).toEqual({ chapter: 0, book: 99 });
	});

	it('knows nothing without a size, and counts words', () => {
		expect(screenOf([0, 1], 0, null, 0.1)).toBeNull();
		expect(countWords('  two\n words ')).toBe(2);
	});
});
