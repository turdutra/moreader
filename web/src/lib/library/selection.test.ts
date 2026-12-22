import { describe, expect, it } from 'vitest';
import { MAX_SELECTED, Selection } from './selection.svelte';

describe('Selection', () => {
	it('starts, ticks and ends', () => {
		const s = new Selection();
		expect(s.active).toBe(false);
		s.pick(4, true);
		expect(s.active).toBe(true);
		s.pick(4, false);
		expect(s.active).toBe(false);
		s.started = true;
		expect(s.active).toBe(true);
		s.stop();
		expect(s.active).toBe(false);
	});

	it('adds everything found to what a tick box selected, without repeats', () => {
		const s = new Selection();
		s.pick(9, true);
		s.add([1, 2, 9]);
		expect([...s.ids]).toEqual([9, 1, 2]);
		s.clear();
		expect(s.ids.size).toBe(0);
		expect(s.active).toBe(true);
	});

	it('takes a range on a shift-click', () => {
		const s = new Selection();
		const shown = [10, 11, 12, 13, 14];
		s.pick(13, true, shown);
		s.pick(11, true, shown);
		expect([...s.ids].sort()).toEqual([11, 12, 13]);
		s.pick(13, false, shown);
		expect([...s.ids]).toEqual([]);
	});

	it('stops at the limit', () => {
		const s = new Selection();
		const many = Array.from({ length: MAX_SELECTED + 1 }, (_, i) => i);
		expect(s.add(many)).toBe(false);
		expect(s.ids.size).toBe(MAX_SELECTED);
	});

	it('knows when a selected book may be hidden', () => {
		const s = new Selection();
		s.seen([{ id: 1 }, { id: 2, hidden: true }]);
		s.add([1]);
		expect(s.mayHaveHidden(true)).toBe(false);
		s.add([3]);
		expect(s.mayHaveHidden(false)).toBe(false);
		expect(s.mayHaveHidden(true)).toBe(true);
		s.add([2]);
		expect(s.mayHaveHidden(false)).toBe(true);
	});

	it('voids what was asked for before it ended', () => {
		const s = new Selection();
		const asked = s.epoch;
		s.pick(1, true);
		expect(s.epoch).toBe(asked);
		s.stop();
		expect(s.epoch).not.toBe(asked);
	});
});
