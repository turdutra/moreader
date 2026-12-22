import { describe, expect, it } from 'vitest';
import {
	SERIES_SORTS,
	WORK_SORTS,
	arrow,
	chooseSort,
	effectiveSort,
	parseSort,
	sortText
} from './sort';

const sort = (value: string) => parseSort(value, WORK_SORTS)!;

describe('library sort', () => {
	it('reads a field and its direction', () => {
		expect(sort('-added')).toEqual({ field: 'added', reversed: true });
		expect(parseSort('name', WORK_SORTS)).toBeNull();
		expect(parseSort('author', SERIES_SORTS)).toBeNull();
		expect(parseSort('price', WORK_SORTS)).toBeNull();
	});

	it('reverses the one already chosen', () => {
		expect(sortText(chooseSort(sort('title'), 'title'))).toBe('-title');
		expect(sortText(chooseSort(sort('-title'), 'title'))).toBe('title');
		expect(sortText(chooseSort(sort('-title'), 'author'))).toBe('author');
	});

	it('points the arrow up for ascending', () => {
		expect(arrow(sort('title'))).toBe('↑');
		expect(arrow(sort('-title'))).toBe('↓');
		expect(arrow(sort('added'))).toBe('↓');
		expect(arrow(sort('-rating'))).toBe('↑');
	});

	it('takes the address, then the choice, then the default', () => {
		const pick = (...c: (string | null)[]) => sortText(effectiveSort(WORK_SORTS, ...c));
		expect(pick('author', 'added', 'rating')).toBe('author');
		expect(pick(null, 'added', 'rating')).toBe('added');
		expect(pick(null, null, 'rating')).toBe('rating');
		expect(pick(null, null, null)).toBe('title');
		// An unknown one in the address does not count.
		expect(pick('price', null, '-published')).toBe('-published');
	});
});
