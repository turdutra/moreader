import { describe, expect, it } from 'vitest';
import { completenessLine, type Completeness } from './completeness';

const base: Completeness = {
	status: null,
	total_volumes: null,
	total_chapters: null,
	missing: [],
	unit: null,
	have: null
};

describe('completenessLine', () => {
	it('says what there is, what is missing and how the series stands', () => {
		expect(
			completenessLine({
				...base,
				status: 'finished',
				total_volumes: 14,
				unit: 'volume',
				have: 10,
				missing: ['5', '7–9']
			})
		).toBe('10 of 14 volumes · missing 5 and 7–9 · finished');
	});

	it('leaves out what is not certain', () => {
		expect(completenessLine({ ...base, unit: 'book', have: 2, missing: ['2'] })).toBe('missing 2');
		expect(completenessLine({ ...base, status: 'ongoing', total_chapters: 1 })).toBe(
			'1 chapter · ongoing'
		);
		expect(completenessLine(null)).toBeNull();
		expect(completenessLine(undefined)).toBeNull();
		expect(completenessLine(base)).toBeNull();
	});

	it('cuts a long list off', () => {
		const missing = ['1', '3', '5', '7', '9', '11', '13', '15', '17'];
		expect(completenessLine({ ...base, missing })).toBe('missing 1, 3, 5, 7, 9, 11, 13, 15, …');
	});
});
