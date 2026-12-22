import { describe, expect, it } from 'vitest';
import { folderFilter } from './counts';
import { emptyFilters, parseFilters } from './filters';
import { ViewMemory, loadLastView, parseViewState, saveLastView, viewHref } from './view';

const state = (query: string) => parseViewState(new URLSearchParams(query));

describe('library views', () => {
	it('reads view, search and sort from the URL', () => {
		expect(state('view=series&q=%20dune%20&sort=-added')).toEqual({
			view: 'series',
			q: 'dune',
			sort: '-added'
		});
		// Each view has its own sorts.
		expect(state('view=series&sort=author').sort).toBeNull();
		expect(state('sort=-published').sort).toBe('-published');
		expect(state('view=nope&sort=price')).toEqual({ view: 'books', q: '', sort: null });
	});

	it('writes the address back with the filters; books is not written', () => {
		expect(viewHref(state(''))).toBe('/');
		expect(viewHref(state('view=folders'))).toBe('/?view=folders');
		const audio = { ...emptyFilters(), formats: ['audio' as const] };
		expect(viewHref(state('view=series&q=a'), audio)).toBe('/?view=series&q=a&format=audio');
		expect(viewHref(state(''), emptyFilters())).toBe('/');
		expect(viewHref(state(''), emptyFilters(), true)).toBe('/?filters=none');
	});

	it('remembers the search of each view; the filters are shared', () => {
		const memory = new ViewMemory();
		expect(memory.href()).toBe('/');
		memory.remember(state('q=raven'));
		memory.remember(state('view=series'));
		expect(memory.href()).toBe('/?view=series');
		expect(memory.href('books')).toBe('/?q=raven');
		const comic = parseFilters(new URLSearchParams('format=comic'));
		expect(memory.href('folders', comic)).toBe('/?view=folders&format=comic');
	});

	it('keeps the sort chosen when an address has none', () => {
		const memory = new ViewMemory();
		memory.remember(state('sort=author'));
		memory.remember(state('q=a'));
		expect(memory.href('books')).toBe('/?q=a&sort=author');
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

describe('folders', () => {
	it('stays inside a folder: its own rules first', () => {
		const audio = { ...emptyFilters(), formats: ['audio' as const] };
		expect(folderFilter({ id: 4, kind: 'folder' }, audio)).toEqual({
			all: [{ in_collection: 4 }, { kind: 'audio' }]
		});
		const smart = { all: [{ author: 'A' }] } as unknown as Record<string, never>;
		expect(folderFilter({ id: 5, kind: 'smart', filter: smart }, emptyFilters())).toEqual({
			all: [smart]
		});
	});
});
