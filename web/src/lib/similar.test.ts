import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SimilarBook } from './api/similar';
import {
	anilistUrl,
	externalKey,
	hardcoverUrl,
	loadBookRow,
	ownCover,
	PENDING_WAIT_MS
} from './similar';

const item = (id: number): SimilarBook => ({
	work: null,
	external: {
		id,
		provider: 'hardcover',
		title: `Book ${id}`,
		authors: [],
		url: 'https://hardcover.app/books/x'
	},
	because: []
});
const ready = (...ids: number[]) => ({ status: 'ready', items: ids.map(item) });
const pending = (...ids: number[]) => ({ status: 'pending', items: ids.map(item) });
const ids = (show: ReturnType<typeof vi.fn>) =>
	show.mock.calls.map(([items]) => (items as SimilarBook[]).map((i) => i.external!.id));

describe('loadBookRow', () => {
	beforeEach(() => void vi.useFakeTimers());
	afterEach(() => void vi.useRealTimers());

	it('shows a ready answer and asks once', async () => {
		const ask = vi.fn().mockResolvedValue(ready(1, 2));
		const show = vi.fn();
		loadBookRow(ask, show);
		await vi.advanceTimersByTimeAsync(PENDING_WAIT_MS * 3);
		expect(ids(show)).toEqual([[1, 2]]);
		expect(ask).toHaveBeenCalledTimes(1);
	});

	it('asks once more, and only once, after a pending answer', async () => {
		const ask = vi.fn().mockResolvedValueOnce(pending(1)).mockResolvedValue(pending(1, 2));
		const show = vi.fn();
		loadBookRow(ask, show);
		await vi.advanceTimersByTimeAsync(PENDING_WAIT_MS - 1);
		expect(ask).toHaveBeenCalledTimes(1);
		await vi.advanceTimersByTimeAsync(PENDING_WAIT_MS * 5);
		expect(ask).toHaveBeenCalledTimes(2);
		expect(ids(show)).toEqual([[1], [1, 2]]);
	});

	it('shows nothing for an empty or failed answer, and keeps the first one', async () => {
		const show = vi.fn();
		loadBookRow(vi.fn().mockResolvedValue(ready()), show);
		loadBookRow(vi.fn().mockRejectedValue(new Error('no')), show);
		await vi.advanceTimersByTimeAsync(PENDING_WAIT_MS * 2);
		expect(show).not.toHaveBeenCalled();
		const ask = vi.fn().mockResolvedValueOnce(pending(1)).mockRejectedValue(new Error('no'));
		loadBookRow(ask, show);
		await vi.advanceTimersByTimeAsync(PENDING_WAIT_MS * 2);
		expect(ids(show)).toEqual([[1]]);
	});

	it('shows nothing once stopped (another book, or the page was left)', async () => {
		const show = vi.fn();
		let answer!: (value: ReturnType<typeof ready>) => void;
		const late = loadBookRow(() => new Promise((resolve) => (answer = resolve)), show);
		late();
		answer(ready(1));
		const ask = vi.fn().mockResolvedValue(pending());
		const waiting = loadBookRow(ask, show);
		await vi.advanceTimersByTimeAsync(0);
		waiting();
		await vi.advanceTimersByTimeAsync(PENDING_WAIT_MS * 2);
		expect(ask).toHaveBeenCalledTimes(1);
		expect(show).not.toHaveBeenCalled();
	});
});

describe('addresses', () => {
	it('links only https hardcover.app pages', () => {
		expect(hardcoverUrl('https://hardcover.app/books/dune')).toBe(
			'https://hardcover.app/books/dune'
		);
		for (const bad of [
			'http://hardcover.app/books/dune',
			'https://hardcover.app.example.com/x',
			'https://nothardcover.app/x',
			'https://user@hardcover.app/x',
			'javascript:alert(1)',
			'/books/dune'
		]) {
			expect(hardcoverUrl(bad), bad).toBeNull();
		}
	});

	it('links only https anilist.co pages', () => {
		expect(anilistUrl('https://anilist.co/manga/30002')).toBe('https://anilist.co/manga/30002');
		for (const bad of [
			'http://anilist.co/manga/1',
			'https://anilist.co.example.com/manga/1',
			'https://hardcover.app/books/dune',
			'https://user@anilist.co/manga/1',
			'javascript:alert(1)'
		]) {
			expect(anilistUrl(bad), bad).toBeNull();
		}
	});

	it('tells books of two providers apart', () => {
		expect(externalKey({ id: 1, provider: 'anilist' })).not.toBe(externalKey({ id: 1 }));
		expect(externalKey({ id: 1 })).toBe(externalKey({ id: 1, provider: 'hardcover' }));
	});

	it('takes covers from this server only', () => {
		expect(ownCover('/api/v1/works/1/similar/2/cover')).toBe('/api/v1/works/1/similar/2/cover');
		expect(ownCover('https://example.com/a.jpg')).toBeNull();
		expect(ownCover('//example.com/a.jpg')).toBeNull();
		expect(ownCover(null)).toBeNull();
	});
});
