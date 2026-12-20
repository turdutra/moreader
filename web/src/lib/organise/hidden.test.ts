import { describe, expect, it } from 'vitest';
import type { OrganisedWork } from '../api/organise';
import { afterHiddenChange, hideLabel } from './hidden';

const work = (id: number, hidden?: boolean): OrganisedWork =>
	({
		id,
		title: `Book ${id}`,
		authors: [],
		kinds: ['epub'],
		missing: false,
		hidden
	}) as OrganisedWork;

describe('after hiding', () => {
	it('removes the works from a list that does not show hidden ones', () => {
		const result = afterHiddenChange(
			{ works: [work(1), work(2), work(3)], total: 10 },
			[2],
			true,
			false
		);
		expect(result.works.map((w) => w.id)).toEqual([1, 3]);
		expect(result.total).toBe(9);
	});

	it('marks them, and keeps the total, in a list that shows hidden ones', () => {
		const result = afterHiddenChange({ works: [work(1), work(2)], total: 2 }, [2], true, true);
		expect(result.works.map((w) => w.hidden)).toEqual([undefined, true]);
		expect(result.total).toBe(2);
	});

	it('hides several at once and ignores ids that are not in the list', () => {
		const result = afterHiddenChange(
			{ works: [work(1), work(2), work(3)], total: 3 },
			[1, 3, 99],
			true,
			false
		);
		expect(result.works.map((w) => w.id)).toEqual([2]);
		expect(result.total).toBe(1);
	});

	it('never lets the total go below zero', () => {
		expect(afterHiddenChange({ works: [work(1)], total: 0 }, [1], true, false).total).toBe(0);
	});
});

describe('after unhiding', () => {
	it('clears the mark and keeps the list', () => {
		const result = afterHiddenChange(
			{ works: [work(1, true), work(2, true)], total: 2 },
			[1],
			false,
			true
		);
		expect(result.works.map((w) => w.hidden)).toEqual([false, true]);
		expect(result.total).toBe(2);
	});
});

it('labels the button by what it does', () => {
	expect(hideLabel(false)).toBe('Hide from my library');
	expect(hideLabel(true)).toBe('Unhide');
});
