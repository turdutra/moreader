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
	filtersFromJson,
	formatsOfKinds,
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

describe('filters in the URL', () => {
	it('says nothing when the address names none', () => {
		expect(url('q=dune&view=series')).toBeNull();
		expect(url('genre=&format=docx')).toBeNull();
	});

	it('reads every group', () => {
		expect(
			url(
				'shelf=4,x&format=ebook,audio&genre=fantasy&status=unread&library=2,x&lang=pt-BR&hidden=1&review=1'
			)
		).toEqual(
			some({
				shelves: [4],
				formats: ['ebook', 'audio'],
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
		expect(url('kind=ebook')?.formats).toEqual(['ebook']);
		// An old address with some of the ebook formats means Ebook.
		expect(url('format=epub,pdf,comic')?.formats).toEqual(['ebook', 'comic']);
	});

	it('writes what it reads', () => {
		const f = some({
			shelves: [2, 5],
			formats: ['ebook'],
			genres: ['fantasy', 'horror'],
			tags: ['Trojan War']
		});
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
	const appliedNow = some({ formats: ['comic'] });
	const fallback = some({ formats: ['ebook'] });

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
		const f = some({ formats: ['ebook', 'audio'], genres: ['fantasy'], showHidden: true });
		expect(filterCount(f)).toBe(4);
		expect(filterCount(some({ shelves: [1, 2] }))).toBe(2);
		expect(sameFilters(f, { ...f, formats: ['audio', 'ebook'] })).toBe(true);
		expect(sameFilters(some({ shelves: [1] }), some({ shelves: [2] }))).toBe(false);
		expect(sameFilters(f, fallback)).toBe(false);
	});
});

describe('what the server is asked', () => {
	it('any choice of a group, all the groups', () => {
		expect(filtersJson(emptyFilters())).toBeNull();
		expect(filtersJson(some({ formats: ['audio'] }))).toEqual({ kind: 'audio' });
		expect(filtersJson(some({ formats: ['ebook', 'comic'] }))).toEqual({
			kind: ['epub', 'pdf', 'mobi', 'fb2', 'comic']
		});
		expect(filtersJson(some({ shelves: [3] }))).toEqual({ in_collection: 3 });
		expect(filtersJson(some({ shelves: [3, 4], tags: ['x'] }))).toEqual({
			all: [{ in_collection: [3, 4] }, { tag: 'x' }]
		});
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
	it('keeps the groups, not conditions, and is null for nothing', () => {
		const f = some({
			formats: ['ebook'],
			shelves: [3],
			tags: ['x'],
			custom: '{}',
			showHidden: true
		});
		const stored = toStored(f);
		expect(stored).toMatchObject({
			formats: ['epub', 'pdf', 'mobi', 'fb2'],
			shelves: [3],
			tags: ['x'],
			show_hidden: true
		});
		expect(fromStored(stored)).toEqual({ ...f, custom: null });
		// Shelves and tags are sent even when empty, so that the server drops them.
		expect(toStored(some({ genres: ['horror'] }))).toMatchObject({ shelves: [], tags: [] });
		expect(fromStored(null)).toBeNull();
		expect(fromStored({ formats: ['docx'] })).toBeNull();
		// A default with some of the ebook formats counts as Ebook.
		expect(fromStored({ formats: ['epub'] })?.formats).toEqual(['ebook']);
	});

	it('writes "not started" as both statuses of the server', () => {
		const stored = toStored(some({ statuses: ['unread'] }));
		expect(stored?.statuses).toEqual(['unread', 'want']);
		expect(fromStored(stored)?.statuses).toEqual(['unread']);
	});

	it('is not dropped by a choice it cannot keep', () => {
		expect(beyondDefault(some({ formats: ['ebook'], tags: ['x'], shelves: [1] }))).toBe(false);
		expect(beyondDefault(some({ custom: '{"all":[{"tag":"x"}]}' }))).toBe(true);
		expect(nothingToKeep(some({ custom: '{"all":[{"tag":"x"}]}' }))).toBe(true);
		expect(nothingToKeep(some({ tags: ['x'] }))).toBe(false);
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

describe('Ebook', () => {
	it('stands for every ebook format, each choice once', () => {
		expect(formatsOfKinds(['fb2', 'audio', 'epub'])).toEqual(['ebook', 'audio']);
		expect(formatsOfKinds(['ebook'])).toEqual(['ebook']);
		expect(formatsOfKinds([])).toEqual([]);
	});
});

describe('a saved filter', () => {
	it('comes back as choices', () => {
		const f = some({
			shelves: [3, 4],
			formats: ['ebook'],
			genres: ['fantasy', 'horror'],
			tags: ['Greece'],
			statuses: ['unread', 'reading'],
			libraries: [2],
			languages: ['en'],
			needsReview: true
		});
		expect(filtersFromJson(filtersJson(f))).toEqual(f);
		expect(filtersFromJson({ kind: 'epub' })).toEqual(some({ formats: ['ebook'] }));
		expect(filtersFromJson({ all: [{ genre: ['war', 'poetry'] }] }).genres).toEqual([
			'war',
			'poetry'
		]);
	});

	it('keeps what the dialog has no words for as conditions', () => {
		const author = { author: 'Poe' };
		expect(filtersFromJson({ all: [{ kind: 'audio' }, author] })).toEqual(
			some({ formats: ['audio'], custom: JSON.stringify(author) })
		);
		// Any of two different fields is not two choices.
		const either = { any: [{ genre: 'war' }, author] };
		expect(filtersFromJson(either)).toEqual(some({ custom: JSON.stringify(either) }));
		// A second condition on a field narrows further.
		const twice = filtersFromJson({ all: [{ tag: 'a' }, { tag: 'b' }] });
		expect(twice.tags).toEqual(['a']);
		expect(twice.custom).toBe('{"tag":"b"}');
		// "Unread" alone is not "Not started".
		expect(filtersFromJson({ read_status: 'unread' }).statuses).toEqual([]);
		expect(filtersFromJson(undefined)).toEqual(emptyFilters());
	});
});
