import { describe, expect, it } from 'vitest';
import {
	clampHalfStars,
	ratingAfterKey,
	ratingFromPointer,
	ratingLabel,
	starPoints,
	starsText
} from './rating';

describe('starsText and ratingLabel', () => {
	it('shows half stars as decimals', () => {
		expect(starsText(1)).toBe('0.5');
		expect(starsText(7)).toBe('3.5');
		expect(starsText(10)).toBe('5');
	});

	it('says it in words', () => {
		expect(ratingLabel(null)).toBe('Not rated');
		expect(ratingLabel(0)).toBe('Not rated');
		expect(ratingLabel(2)).toBe('Rated 1 out of 5 star');
		expect(ratingLabel(7)).toBe('Rated 3.5 out of 5 stars');
	});
});

describe('clampHalfStars', () => {
	it('keeps whole numbers from 0 to 10', () => {
		expect(clampHalfStars(-3)).toBe(0);
		expect(clampHalfStars(11)).toBe(10);
		expect(clampHalfStars(4.4)).toBe(4);
		expect(clampHalfStars(Number.NaN)).toBe(0);
	});
});

describe('ratingAfterKey', () => {
	it('steps by half a star and stops at the ends', () => {
		expect(ratingAfterKey(3, 'ArrowRight')).toBe(4);
		expect(ratingAfterKey(3, 'ArrowUp')).toBe(4);
		expect(ratingAfterKey(3, 'ArrowLeft')).toBe(2);
		expect(ratingAfterKey(10, 'ArrowRight')).toBe(10);
		expect(ratingAfterKey(0, 'ArrowLeft')).toBe(0);
	});

	it('jumps with Home and End and clears with Delete', () => {
		expect(ratingAfterKey(5, 'Home')).toBe(0);
		expect(ratingAfterKey(5, 'End')).toBe(10);
		expect(ratingAfterKey(5, 'Delete')).toBe(0);
		expect(ratingAfterKey(5, 'Backspace')).toBe(0);
	});

	it('ignores other keys', () => {
		expect(ratingAfterKey(5, 'a')).toBeNull();
		expect(ratingAfterKey(5, 'Tab')).toBeNull();
	});
});

describe('ratingFromPointer', () => {
	it('maps the left half of a star to a half star', () => {
		// five stars in 100px: each star is 20px, each half 10px
		expect(ratingFromPointer(1, 100)).toBe(1);
		expect(ratingFromPointer(10, 100)).toBe(1);
		expect(ratingFromPointer(11, 100)).toBe(2);
		expect(ratingFromPointer(55, 100)).toBe(6);
		expect(ratingFromPointer(100, 100)).toBe(10);
	});

	it('clamps outside the row and survives a zero width', () => {
		expect(ratingFromPointer(-20, 100)).toBe(0);
		expect(ratingFromPointer(500, 100)).toBe(10);
		expect(ratingFromPointer(5, 0)).toBe(0);
	});
});

describe('starPoints', () => {
	it('has ten points, the first straight up', () => {
		const points = starPoints(10, 10, 9, 4).split(' ');
		expect(points).toHaveLength(10);
		expect(points[0]).toBe('10.00,1.00');
	});
});
