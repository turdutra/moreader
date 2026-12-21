import { describe, expect, it } from 'vitest';
import type { WorkSummary } from '../api/works';
import { countBySeries, folderFilter, pooled } from './counts';
import {
	ViewMemory,
	chipFilter,
	loadLastView,
	parseViewState,
	saveLastView,
	scrolled,
	viewHref
} from './view';

const state = (query: string) => parseViewState(new URLSearchParams(query));

describe('library views', () => {
	it('reads view, kind and search from the URL', () => {
		expect(state('view=series&kind=audio&q=dune')).toMatchObject({
			view: 'series',
			kind: 'audio',
			q: 'dune'
		});
		expect(state('view=nope&kind=ebook')).toMatchObject({ view: 'books', kind: 'ebook' });
	});

	it('writes the address back; books is not written', () => {
		expect(viewHref(state(''))).toBe('/');
		expect(viewHref(state('kind=audio'))).toBe('/?kind=audio');
		expect(viewHref(state('view=folders'))).toBe('/?view=folders');
		expect(viewHref(state('view=series&kind=audio&q=a'))).toBe('/?view=series&q=a&kind=audio');
	});

	it('remembers each view on its own', () => {
		const memory = new ViewMemory();
		expect(memory.href()).toBe('/');
		memory.remember(state('q=raven'));
		memory.remember(state('view=series&kind=comic'));
		expect(memory.href()).toBe('/?view=series&kind=comic');
		expect(memory.href('books')).toBe('/?q=raven');
		expect(memory.href('folders')).toBe('/?view=folders');
	});

	it('keeps only the last view across restarts', () => {
		const data = new Map<string, string>();
		const storage = {
			getItem: (k: string) => data.get(k) ?? null,
			setItem: (k: string, v: string) => void data.set(k, v)
		} as unknown as Storage;
		expect(loadLastView(storage)).toBe('books');
		saveLastView(storage, 'folders');
		expect(loadLastView(storage)).toBe('folders');
		expect(loadLastView(null)).toBe('books');
	});
});

describe('chips', () => {
	it('makes a filter of the format chip and the custom filter', () => {
		expect(chipFilter({ kind: null })).toBeNull();
		expect(chipFilter({ kind: 'audio' })).toEqual({ kind: 'audio' });
		expect(chipFilter({ kind: 'ebook', filter: '{"any":[{"tag":"x"}]}' })).toEqual({
			all: [{ kind: ['epub', 'mobi', 'fb2', 'pdf'] }, { any: [{ tag: 'x' }] }]
		});
		expect(chipFilter({ kind: null }, [{ series: 3 }])).toEqual({ all: [{ series: 3 }] });
	});

	it('stays inside a folder: its own rules first', () => {
		expect(folderFilter({ id: 4, kind: 'folder' }, { kind: 'audio' })).toEqual({
			all: [{ in_collection: 4 }, { kind: 'audio' }]
		});
		const smart = { all: [{ author: 'A' }] } as unknown as Record<string, never>;
		expect(folderFilter({ id: 5, kind: 'smart', filter: smart }, { kind: null })).toEqual({
			all: [smart]
		});
	});

	it('hides the row going down and shows it going up', () => {
		let s = { y: 0, hidden: false };
		s = scrolled(s, 50);
		expect(s.hidden).toBe(false);
		s = scrolled(s, 400);
		expect(s.hidden).toBe(true);
		s = scrolled(s, 398); // too little to count
		expect(s.hidden).toBe(true);
		s = scrolled(s, 300);
		expect(s.hidden).toBe(false);
		expect(scrolled({ y: 200, hidden: true }, 10).hidden).toBe(false);
	});
});

describe('counts', () => {
	it('counts the matching books of each series', () => {
		const work = (series: number | null) =>
			({ series: series === null ? null : { id: series, name: 's' } }) as WorkSummary;
		expect([...countBySeries([work(1), work(null), work(1), work(2)])]).toEqual([
			[1, 2],
			[2, 1]
		]);
	});

	it('runs every task, a few at a time', async () => {
		let running = 0;
		let most = 0;
		const done: number[] = [];
		await pooled([1, 2, 3, 4, 5], 2, async (n) => {
			running += 1;
			most = Math.max(most, running);
			await new Promise((r) => setTimeout(r, 1));
			done.push(n);
			running -= 1;
		});
		expect(most).toBe(2);
		expect(done.sort()).toEqual([1, 2, 3, 4, 5]);
	});
});
