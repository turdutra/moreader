import { describe, expect, it } from 'vitest';
import { buildQuery } from '../url';
import {
	beyondDefault,
	nothingToKeep,
	withoutFilters,
	effectiveFilters,
	emptyFilters,
	filterCount,
	filterQuery,
	filtersJson,
	FIRST_GENRES,
	firstGenres,
	fromStored,
	loadDefault,
	parseFilters,
	sameFilters,
	storeDefault,
	toStored,
	type LibraryFilters
} from './filters';

const url = (query: string) => parseFilters(new URLSearchParams(query));
const some = (patch: Partial<LibraryFilters>): LibraryFilters => ({ ...emptyFilters(), ...patch });

describe('the genres listed first', () => {
	const rows = Array.from({ length: 12 }, (_, i) => ({ slug: `g${i}`, count: i }));

	it('are those of most books, most first', () => {
		expect(firstGenres(rows, []).map((r) => r.count)).toEqual([11, 10, 9, 8, 7, 6, 5, 4]);
		expect(firstGenres(rows, [])).toHaveLength(FIRST_GENRES);
	});

	it('and the ticked ones, whatever their number', () => {
		expect(firstGenres(rows, ['g0', 'g11']).map((r) => r.slug)).toEqual([
			'g11',
			'g10',
			'g9',
			'g8',
			'g7',
			'g6',
			'g5',
			'g4',
			'g0'
		]);
	});
});

describe('filters in the URL', () => {
	it('says nothing when the address names none', () => {
		expect(url('q=dune&view=series')).toBeNull();
		expect(url('genre=&format=docx')).toBeNull();
	});

	it('reads every group', () => {
		expect(
			url('format=epub,audio&genre=fantasy&status=unread&library=2,x&lang=pt-BR&hidden=1&review=1')
		).toEqual(
			some({
				formats: ['epub', 'audio'],
				genres: ['fantasy'],
				statuses: ['unread'],
				libraries: [2],
				languages: ['pt-BR'],
				showHidden: true,
				needsReview: true
			})
		);
	});

	it('understands "no filter" and the old format chips', () => {
		expect(url('filters=none')).toEqual(emptyFilters());
		expect(url('kind=audio')?.formats).toEqual(['audio']);
		expect(url('kind=ebook')?.formats).toEqual(['epub', 'mobi', 'fb2', 'pdf']);
	});

	it('writes what it reads', () => {
		const f = some({ formats: ['pdf'], genres: ['fantasy', 'horror'], tags: ['Trojan War'] });
		expect(parseFilters(new URLSearchParams(buildQuery(filterQuery(f))))).toEqual(f);
		// A comma is part of a tag.
		const comma = some({ tags: ['Fiction, historical', 'Greece'] });
		expect(parseFilters(new URLSearchParams(buildQuery(filterQuery(comma))))).toEqual(comma);
		expect(filterQuery(emptyFilters()).filters).toBeUndefined();
		expect(filterQuery(emptyFilters(), true).filters).toBe('none');
	});
});

describe('the page to come back to after a session ended', () => {
	it('keeps no filters of the library', () => {
		expect(withoutFilters('/?view=series&q=a&format=pdf&tag=x&tag=y&hidden=1')).toBe(
			'/?view=series&q=a'
		);
		expect(withoutFilters('/folders/3?library=2&filters=none')).toBe('/folders/3');
		expect(withoutFilters('/journal?review=1')).toBe('/journal?review=1');
	});
});

describe('which filters hold', () => {
	const address = some({ formats: ['audio'] });
	const appliedNow = some({ formats: ['pdf'] });
	const fallback = some({ formats: ['epub'] });

	it('the address, then what was applied, then the default', () => {
		expect(effectiveFilters(address, appliedNow, fallback)).toBe(address);
		expect(effectiveFilters(null, appliedNow, fallback)).toBe(appliedNow);
		expect(effectiveFilters(null, null, fallback)).toBe(fallback);
		expect(effectiveFilters(null, null, null)).toEqual(emptyFilters());
		// Cleared on purpose: the default does not come back.
		expect(effectiveFilters(emptyFilters(), null, fallback)).toEqual(emptyFilters());
		expect(effectiveFilters(null, emptyFilters(), fallback)).toEqual(emptyFilters());
	});

	it('counts and compares them', () => {
		expect(filterCount(emptyFilters())).toBe(0);
		const f = some({ formats: ['epub', 'pdf'], genres: ['fantasy'], showHidden: true });
		expect(filterCount(f)).toBe(4);
		expect(sameFilters(f, { ...f, formats: ['pdf', 'epub'] })).toBe(true);
		expect(sameFilters(f, fallback)).toBe(false);
	});
});

describe('what the server is asked', () => {
	it('any choice of a group, all the groups', () => {
		expect(filtersJson(emptyFilters())).toBeNull();
		expect(filtersJson(some({ formats: ['epub'] }))).toEqual({ kind: 'epub' });
		expect(
			filtersJson(
				some({ genres: ['fantasy', 'horror'], statuses: ['unread', 'reading'], libraries: [3] })
			)
		).toEqual({
			all: [
				{ any: [{ genre: 'fantasy' }, { genre: 'horror' }] },
				{ read_status: ['unread', 'want', 'reading'] },
				{ library_id: 3 }
			]
		});
		expect(filtersJson(some({ showHidden: true }))).toBeNull();
		expect(filtersJson(some({ needsReview: true, custom: '{"all":[{"tag":"x"}]}' }))).toEqual({
			all: [{ match_state: 'needs_review' }, { all: [{ tag: 'x' }] }]
		});
	});
});

describe('the default', () => {
	it('keeps the groups, not tags or conditions, and is null for nothing', () => {
		const f = some({ formats: ['epub'], tags: ['x'], custom: '{}', showHidden: true });
		const stored = toStored(f);
		expect(stored).toMatchObject({ formats: ['epub'], show_hidden: true });
		expect(fromStored(stored)).toEqual(some({ formats: ['epub'], showHidden: true }));
		expect(toStored(some({ tags: ['x'] }))).toBeNull();
		expect(fromStored(null)).toBeNull();
		expect(fromStored({ formats: ['docx'] })).toBeNull();
	});

	it('writes "not started" as both statuses of the server', () => {
		const stored = toStored(some({ statuses: ['unread'] }));
		expect(stored?.statuses).toEqual(['unread', 'want']);
		expect(fromStored(stored)?.statuses).toEqual(['unread']);
	});

	it('is not dropped by a choice it cannot keep', () => {
		expect(beyondDefault(some({ formats: ['pdf'] }))).toBe(false);
		expect(beyondDefault(some({ formats: ['pdf'], tags: ['x'] }))).toBe(true);
		expect(nothingToKeep(some({ tags: ['x'] }))).toBe(true);
		expect(nothingToKeep(some({ custom: '{"all":[{"tag":"x"}]}' }))).toBe(true);
		expect(nothingToKeep(some({ formats: ['pdf'], tags: ['x'] }))).toBe(false);
		// Nothing chosen removes the default on purpose.
		expect(nothingToKeep(emptyFilters())).toBe(false);
	});

	it('has a copy in the browser for offline', () => {
		const data = new Map<string, string>();
		const storage = {
			getItem: (k: string) => data.get(k) ?? null,
			setItem: (k: string, v: string) => void data.set(k, v),
			removeItem: (k: string) => void data.delete(k)
		} as unknown as Storage;
		storeDefault(storage, 7, { genres: ['fantasy'] });
		expect(fromStored(loadDefault(storage, 7))?.genres).toEqual(['fantasy']);
		expect(loadDefault(storage, 8)).toBeNull();
		storeDefault(storage, 7, null);
		expect(loadDefault(storage, 7)).toBeNull();
	});
});
