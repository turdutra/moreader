import { describe, expect, it } from 'vitest';
import type { CollectionInfo } from '../api/organise';
import { deleteAlone } from './deleteShelf';
import { emptyFilters, parseFilters } from './filters';
import { folded } from './fold';
import { folderAddress } from './oldAddress';
import {
	insideOf,
	knownShelves,
	namesGoneShelf,
	orderedShelf,
	pathName,
	savedFiltersOf,
	shelvesOf
} from './shelves';
import { effectiveSort, SHELF_SORTS, WORK_SORTS } from './sort';
import { AS_FOUND, termsEdit, termsOf, withTag } from './terms';
import { added, noteUses, readUses } from './uses';
import { parseViewState, viewHref, ViewMemory } from './view';

const state = (query: string) => parseViewState(new URLSearchParams(query));
const some = (patch: object) => ({ ...emptyFilters(), ...patch });
const folder = (id: number, name: string, more: Partial<CollectionInfo> = {}) =>
	({
		id,
		name,
		parent_id: null,
		kind: 'folder',
		ordered: false,
		mine: true,
		...more
	}) as CollectionInfo;

describe('the address of the Library', () => {
	it('reads search and sort', () => {
		expect(state('q=%20dune%20&sort=-published')).toEqual({ q: 'dune', sort: '-published' });
		expect(state('sort=price')).toEqual({ q: '', sort: null });
		expect(state('sort=shelf').sort).toBe('shelf');
	});

	it('writes them back with the filters', () => {
		expect(viewHref(state(''))).toBe('/');
		expect(viewHref(state('q=a'), some({ formats: ['audio'] }))).toBe('/?q=a&format=audio');
		expect(viewHref(state(''), emptyFilters())).toBe('/');
		expect(viewHref(state(''), emptyFilters(), true)).toBe('/?filters=none');
	});

	it('remembers the search and the sort', () => {
		const memory = new ViewMemory();
		expect(memory.href()).toBe('/');
		memory.remember(state('sort=author'));
		memory.remember(state('q=a'));
		expect(memory.href()).toBe('/?q=a&sort=author');
		expect(memory.href(parseFilters(new URLSearchParams('format=comic')))).toBe(
			'/?q=a&sort=author&format=comic'
		);
	});

	it('leads old addresses somewhere sensible', () => {
		expect(state('view=series&q=dune&sort=-name')).toEqual({ q: 'dune', sort: '-title' });
		// The old Folders view searched folder names.
		expect(state('view=folders&q=fiction')).toEqual({ q: '', sort: null });
	});

	it('leads the page of a folder to its books', () => {
		expect(folderAddress(folder(4, 'Trip'))).toBe('/?shelf=4');
		expect(folderAddress(folder(5, 'Saga', { ordered: true }))).toBe('/?sort=shelf&shelf=5');
		const filter = { all: [{ kind: 'audio' }] } as unknown as CollectionInfo['filter'];
		expect(folderAddress(folder(6, 'Ears', { kind: 'smart', filter }))).toBe('/?format=audio');
		// An empty filter shows everything, not the default.
		expect(folderAddress(folder(7, 'All', { kind: 'smart', filter: undefined }))).toBe(
			'/?filters=none'
		);
	});
});

describe('shelves', () => {
	const all = [
		folder(1, 'Fiction'),
		folder(2, 'Fantasy', { parent_id: 1, ordered: true }),
		folder(3, 'Old', { parent_id: 2 }),
		folder(4, 'Ravens', { kind: 'smart' }),
		folder(5, 'Theirs', { mine: false })
	];

	it('are my normal folders, named with their path', () => {
		expect(shelvesOf(all).map((s) => s.name)).toEqual([
			'Fiction',
			'Fiction / Fantasy',
			'Fiction / Fantasy / Old'
		]);
		expect(savedFiltersOf(all).map((s) => s.name)).toEqual(['Ravens']);
		// A folder whose parent is not there has its own name.
		expect(pathName(folder(9, 'Lost', { parent_id: 99 }), all)).toBe('Lost');
	});

	it('know what is inside them', () => {
		expect(insideOf(all, 1)).toEqual(['Fiction / Fantasy', 'Fiction / Fantasy / Old']);
		expect(insideOf(all, 3)).toEqual([]);
	});

	it('drop out of a filter when they are gone', () => {
		expect(knownShelves(some({ shelves: [1, 42] }), all).shelves).toEqual([1]);
		const kept = some({ shelves: [5] });
		expect(knownShelves(kept, all)).toBe(kept);
	});

	it('offer their own order only as the one reading list in the filter', () => {
		expect(orderedShelf(some({ shelves: [2] }), all)).toBe(2);
		expect(orderedShelf(some({ shelves: [2], formats: ['audio'] }), all)).toBe(2);
		expect(orderedShelf(some({ shelves: [1] }), all)).toBeNull();
		expect(orderedShelf(some({ shelves: [1, 2] }), all)).toBeNull();
		expect(orderedShelf(some({ shelves: [2], custom: '{"in_collection":1}' }), all)).toBeNull();
		expect(effectiveSort(SHELF_SORTS, 'shelf').field).toBe('shelf');
		// "My order" is offered, never taken by itself.
		expect(effectiveSort(SHELF_SORTS, null, undefined).field).toBe('title');
		// A remembered "My order" does not hold without such a shelf.
		expect(effectiveSort(WORK_SORTS, 'shelf', null, 'author').field).toBe('author');
	});
});

describe('a folded group', () => {
	const rows = ['a', 'b', 'c', 'd', 'e'].map((name, i) => ({ key: name, name, count: i }));
	const shown = (uses: Record<string, number>, kept: string[] = []) =>
		folded(rows, uses, kept).map((r) => r.key);

	it('shows those of most books', () => {
		expect(shown({})).toEqual(['e', 'd', 'c']);
	});

	it('shows the ones filtered by most often first', () => {
		expect(shown({ a: 3, b: 1 })).toEqual(['a', 'b', 'e']);
	});

	it('keeps what is ticked in view', () => {
		expect(shown({}, ['a'])).toEqual(['e', 'd', 'c', 'a']);
	});
});

describe('use counts', () => {
	it('are counted per reader and kind on this device', () => {
		const data = new Map<string, string>();
		const storage = {
			getItem: (k: string) => data.get(k) ?? null,
			setItem: (k: string, v: string) => void data.set(k, v)
		} as unknown as Storage;
		noteUses(storage, 1, 'shelf', [4, 5]);
		noteUses(storage, 1, 'shelf', [4]);
		expect(readUses(storage, 1, 'shelf')).toEqual({ 4: 2, 5: 1 });
		expect(readUses(storage, 2, 'shelf')).toEqual({});
		expect(readUses(storage, 1, 'genre')).toEqual({});
		data.set('moreader.library.uses.genre.1', 'nonsense');
		expect(readUses(storage, 1, 'genre')).toEqual({});
		expect(readUses(null, 1, 'shelf')).toEqual({});
		expect(added([1, 2], [2, 3])).toEqual([3]);
	});
});

describe('genres and tags of a book', () => {
	it('lists genres before tags', () => {
		expect(termsOf(['war'], ['Troy']).map((t) => t.value)).toEqual(['war', 'Troy']);
	});

	it('adds a tag once, up to fifteen', () => {
		expect(withTag(['Troy'], ' troy ')).toEqual(['Troy']);
		expect(withTag([], '  ')).toEqual([]);
		expect(withTag([], ' Sea ')).toEqual(['Sea']);
		const full = Array.from({ length: 15 }, (_, i) => `t${i}`);
		expect(withTag(full, 'more')).toEqual(full);
	});

	it('sends only what changed', () => {
		const before = { genres: ['war', 'poetry'], tags: ['Troy'] };
		expect(termsEdit(before, { genres: ['poetry', 'war'], tags: ['Troy'] })).toBeNull();
		expect(termsEdit(before, { genres: ['war'], tags: ['Troy'] })).toEqual({ genres: ['war'] });
		expect(termsEdit(before, { genres: before.genres, tags: [] })).toEqual({ tags: [] });
		expect(AS_FOUND).toEqual({ unlock: ['genres', 'tags'] });
	});
});

describe('deleting a shelf', () => {
	const tree = [
		folder(1, 'Fiction'),
		folder(2, 'Fantasy', { parent_id: 1 }),
		folder(3, 'Old', { parent_id: 2 }),
		folder(4, 'Ravens', { kind: 'smart', parent_id: 1 }),
		folder(5, 'Other')
	];
	const ops = (failing?: number) => {
		const calls: string[] = [];
		return {
			calls,
			list: async () => tree,
			move: async (id: number, parent: null) => {
				if (id === failing) throw new Error('no network');
				calls.push(`move ${id} ${parent}`);
			},
			remove: async (id: number) => void calls.push(`delete ${id}`)
		};
	};

	it('moves what is directly inside to the top first, saved filters too', async () => {
		const done = ops();
		await deleteAlone(1, done);
		// The grandchild comes along with its parent.
		expect(done.calls).toEqual(['move 2 null', 'move 4 null', 'delete 1']);
	});

	it('deletes nothing when a move fails', async () => {
		const done = ops(4);
		await expect(deleteAlone(1, done)).rejects.toThrow('Nothing was deleted. no network');
		expect(done.calls).toEqual(['move 2 null']);
	});

	it('deletes nothing when the list cannot be read', async () => {
		const done = ops();
		done.list = () => Promise.reject(new Error('no network'));
		await expect(deleteAlone(1, done)).rejects.toThrow('Nothing was deleted.');
		expect(done.calls).toEqual([]);
	});
});

describe('a saved filter that names a shelf', () => {
	const all = [folder(1, 'Fiction')];

	it('knows when the shelf is gone, at any depth', () => {
		expect(namesGoneShelf({ in_collection: 1 }, all)).toBe(false);
		expect(namesGoneShelf({ in_collection: 9 }, all)).toBe(true);
		expect(namesGoneShelf({ all: [{ kind: 'audio' }, { in_collection: [1, 9] }] }, all)).toBe(true);
		expect(namesGoneShelf({ any: [{ all: [{ in_collection: 9 }] }] }, all)).toBe(true);
		expect(namesGoneShelf({ tag: 'x' }, all)).toBe(false);
		expect(namesGoneShelf(undefined, all)).toBe(false);
	});
});
