import { describe, expect, it } from 'vitest';
import type { components } from './api/schema';
import { entryDate, groupByYear, yearChoices } from './history';

type ReadEntry = components['schemas']['ReadEntry'];

function entry(
	id: number,
	status: 'want' | 'reading' | 'finished' | 'abandoned',
	started: string | null,
	finished: string | null,
	createdAt = 1_700_000_000
): ReadEntry {
	return {
		read: {
			id,
			work_id: 1,
			status,
			started_on: started,
			finished_on: finished,
			format_hint: null,
			created_at: createdAt,
			updated_at: createdAt
		},
		work: { id: 1, title: 'T', cover_url: null, authors: [] }
	};
}

describe('entryDate', () => {
	it('prefers the end, then the start, then the day it was added', () => {
		expect(entryDate(entry(1, 'finished', '2024-01-01', '2024-02-02'))).toBe('2024-02-02');
		expect(entryDate(entry(2, 'reading', '2024-03-03', null))).toBe('2024-03-03');
		const added = new Date(2023, 10, 14, 12).getTime() / 1000;
		expect(entryDate(entry(3, 'want', null, null, added))).toBe('2023-11-14');
	});
});

describe('groupByYear', () => {
	it('keeps the order and starts a group when the year changes', () => {
		const groups = groupByYear([
			entry(1, 'reading', '2024-07-01', null),
			entry(2, 'finished', null, '2024-01-01'),
			entry(3, 'finished', null, '2023-12-31'),
			entry(4, 'finished', null, '2023-01-01')
		]);
		expect(groups.map((g) => [g.year, g.entries.map((e) => e.read.id)])).toEqual([
			[2024, [1, 2]],
			[2023, [3, 4]]
		]);
	});

	it('is empty for nothing', () => {
		expect(groupByYear([])).toEqual([]);
	});
});

describe('yearChoices', () => {
	it('adds the current year once, newest first', () => {
		expect(yearChoices([2022, 2024], 2026)).toEqual([2026, 2024, 2022]);
		expect(yearChoices([2026, 2024], 2026)).toEqual([2026, 2024]);
		expect(yearChoices([], 2026)).toEqual([2026]);
	});
});
