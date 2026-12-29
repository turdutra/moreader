import { describe, expect, it, vi } from 'vitest';
import type { SeriesSummary } from '../api/comics';
import { createApi } from '../api/client';
import { listLibrary, type LibraryEntry } from '../api/library';
import type { OrganisedWork } from '../api/organise';
import { appendEntries, booksBySeries, entryWorks, seriesCountText, withWorks } from './entries';
import { emptyFilters } from './filters';
import { SeriesBooks } from './seriesBooks.svelte';
import { Selection } from './selection.svelte';

const book = (id: number): LibraryEntry => ({ work: { id, title: `B${id}` } as OrganisedWork });
const series = (id: number, matching: number, more: Partial<SeriesSummary> = {}): LibraryEntry => ({
	series: {
		id,
		name: `S${id}`,
		work_count: matching,
		matching_count: matching,
		finished_count: 0,
		...more
	}
});

describe('the cards of the one list', () => {
	const mixed = [book(1), series(1, 3), book(2)];

	it('tells books and series apart; a series of one book comes as a book', () => {
		expect(entryWorks(mixed).map((w) => w.id)).toEqual([1, 2]);
	});

	it('does not show a card twice when more is loaded', () => {
		const more = appendEntries(mixed, [book(2), series(1, 3), book(3), series(3, 2)]);
		// A series and a book may have the same number.
		expect(more.map((e) => e.series?.name ?? e.work?.title)).toEqual([
			'B1',
			'S1',
			'B2',
			'B3',
			'S3'
		]);
	});

	it('keeps the series where they are when a book card leaves or is marked', () => {
		const works = [{ id: 2, title: 'B2', hidden: true } as OrganisedWork];
		expect(withWorks(mixed, works)).toEqual([series(1, 3), { work: works[0] }]);
	});

	it('reads the books of each series off the ids of everything', () => {
		const found = booksBySeries([...mixed, series(2, 2)], [1, 11, 12, 13, 2, 21, 22, 99]);
		expect([...found]).toEqual([
			[1, [11, 12, 13]],
			[2, [21, 22]]
		]);
	});

	it('guesses nothing where the ids are cut off or are of another list', () => {
		expect(booksBySeries(mixed, [1, 11]).size).toBe(0);
		expect(booksBySeries(mixed, [7, 11, 12, 13]).size).toBe(0);
	});

	it('asks the server for a page of them', async () => {
		const fetchFn = vi.fn<typeof fetch>(
			async () =>
				new Response(JSON.stringify({ total: 1, work_total: 3, items: [series(1, 3)] }), {
					headers: { 'content-type': 'application/json' }
				})
		);
		const client = createApi({ fetch: fetchFn, baseUrl: 'http://server' });
		const page = await listLibrary({ q: 'a', sort: '-added', limit: 48, offset: 48 }, client);
		expect(page.work_total).toBe(3);
		const url = new URL((fetchFn.mock.calls[0][0] as Request).url);
		expect(url.pathname + url.search).toBe('/api/v1/library?q=a&sort=-added&limit=48&offset=48');
	});
});

describe('the line under a series', () => {
	const of = (e: LibraryEntry) => e.series!;
	const audio = { ...emptyFilters(), formats: ['audio' as const] };

	it('says how many books and how many are finished', () => {
		expect(seriesCountText(of(series(1, 12)), emptyFilters(), false)).toBe('12 books');
		expect(
			seriesCountText(of(series(1, 12, { finished_count: 3 })), emptyFilters(), false)
		).toContain('12 books · 3');
	});

	it('says how many match with a filter or a search on', () => {
		const some = of(series(1, 2, { work_count: 7 }));
		expect(seriesCountText(some, audio, false)).toBe('2 of 7 as audiobook');
		expect(seriesCountText(some, emptyFilters(), true)).toBe('2 of 7 match');
		// A search that finds all of them changes nothing.
		expect(seriesCountText(of(series(1, 7)), emptyFilters(), true)).toBe('7 books');
	});
});

describe('selecting series cards', () => {
	it('asks once for the books of a series, and forgets them with the list', async () => {
		const books = new SeriesBooks();
		const load = vi.fn(async () => [4, 5]);
		expect(await books.of(1, load)).toEqual([4, 5]);
		expect(await books.of(1, load)).toEqual([4, 5]);
		expect(load).toHaveBeenCalledTimes(1);
		books.clear();
		expect(books.get(1)).toBeUndefined();
	});

	it('learns every card from one request, also the cards loaded later', async () => {
		const books = new SeriesBooks();
		const load = vi.fn(async () => [1, 11, 12, 21, 22]);
		await books.learn([book(1), series(1, 2)], load);
		await books.learn([book(1), series(1, 2), series(2, 2)], load);
		expect(books.get(2)).toEqual([21, 22]);
		expect(load).toHaveBeenCalledTimes(1);
	});

	it('drops an answer for a list that has changed', async () => {
		const books = new SeriesBooks();
		let answer: (ids: number[]) => void = () => {};
		const learning = books.learn([series(1, 2)], () => new Promise((r) => (answer = r)));
		books.clear();
		answer([1, 2]);
		await learning;
		expect(books.get(1)).toBeUndefined();
	});

	it('takes a shift-click range across books and series', () => {
		const selection = new Selection();
		const keys = ['w1', 's1', 'w2', 's2'];
		expect(selection.span('s1')).toEqual(['s1']);
		expect(selection.span('s2', keys)).toEqual(['s1', 'w2', 's2']);
	});
});
