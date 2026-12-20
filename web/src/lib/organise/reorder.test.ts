import { describe, expect, it } from 'vitest';
import { canMoveBy, moveAnnouncement, moveDown, moveItem, moveUp, sameOrder } from './reorder';

describe('moveItem', () => {
	it('moves one entry and keeps the rest in order', () => {
		expect(moveItem([1, 2, 3, 4], 0, 2)).toEqual([2, 3, 1, 4]);
		expect(moveItem([1, 2, 3, 4], 3, 0)).toEqual([4, 1, 2, 3]);
	});

	it('does not change its input', () => {
		const list = [1, 2, 3];
		moveItem(list, 0, 2);
		expect(list).toEqual([1, 2, 3]);
	});

	it('clamps the target and ignores a bad source', () => {
		expect(moveItem([1, 2, 3], 1, 99)).toEqual([1, 3, 2]);
		expect(moveItem([1, 2, 3], 1, -5)).toEqual([2, 1, 3]);
		expect(moveItem([1, 2, 3], 7, 0)).toEqual([1, 2, 3]);
		expect(moveItem([], 0, 1)).toEqual([]);
	});

	it('moves up and down by one, and stops at the ends', () => {
		expect(moveUp([1, 2, 3], 2)).toEqual([1, 3, 2]);
		expect(moveUp([1, 2, 3], 0)).toEqual([1, 2, 3]);
		expect(moveDown([1, 2, 3], 0)).toEqual([2, 1, 3]);
		expect(moveDown([1, 2, 3], 2)).toEqual([1, 2, 3]);
	});
});

describe('helpers', () => {
	it('knows which buttons to disable', () => {
		expect(canMoveBy(3, 0, -1)).toBe(false);
		expect(canMoveBy(3, 0, 1)).toBe(true);
		expect(canMoveBy(3, 2, 1)).toBe(false);
		expect(canMoveBy(3, 1, -1)).toBe(true);
		expect(canMoveBy(0, 0, 1)).toBe(false);
	});

	it('compares orders', () => {
		expect(sameOrder([1, 2], [1, 2])).toBe(true);
		expect(sameOrder([1, 2], [2, 1])).toBe(false);
		expect(sameOrder([1], [1, 2])).toBe(false);
	});

	it('announces a move for a screen reader', () => {
		expect(moveAnnouncement('Dune', 1, 5)).toBe('Dune moved to position 2 of 5');
	});
});
