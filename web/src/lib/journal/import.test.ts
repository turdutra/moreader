import { describe, expect, it } from 'vitest';
import type { ImportCounts, ImportLine } from '../api/imports';
import { addedLines, countLines, lineState } from './import';

const counts: ImportCounts = {
	lines: 4,
	library: 1,
	new: 2,
	already_there: 0,
	unreadable: 1,
	nothing: 0,
	age_limit: 0,
	books: 3,
	reads: 1,
	reviews: 2,
	shelved: 0,
	shelves_left_out: 0
};

const line: ImportLine = { line: 3, title: 'Dune', state: 'library', work_title: 'Duna' };

describe('what an import preview says', () => {
	it('gives the numbers and leaves out the zeros', () => {
		expect(countLines(counts)).toEqual([
			'4 books in the file',
			'In your library: 1',
			'Not in your library: 2',
			'Lines that cannot be read: 1'
		]);
		expect(addedLines(counts)).toEqual(['1 read', '2 ratings and reviews']);
		expect(addedLines({ ...counts, reads: 0, reviews: 0 })).toEqual([]);
	});

	it('names the book of the library, or why a line cannot be read', () => {
		expect(lineState(line)).toBe('In your library: Duna');
		expect(lineState({ ...line, state: 'unreadable', work_title: null, problem: 'no_title' })).toBe(
			'Cannot be read: no title'
		);
	});
});
