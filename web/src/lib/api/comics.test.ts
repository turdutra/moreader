import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, createApi } from './client';
import {
	getPages,
	getSeries,
	listSeries,
	pageUrl,
	seriesCoverWorkId,
	setReadingDirection
} from './comics';

const json = (body: unknown, status = 200) =>
	new Response(JSON.stringify(body), {
		status,
		headers: { 'content-type': 'application/json' }
	});

afterEach(() => vi.unstubAllGlobals());

describe('page URLs', () => {
	it('builds the image URL, with or without a width', () => {
		expect(pageUrl(7, 0)).toBe('/api/v1/items/7/pages/0');
		expect(pageUrl(7, 12, 1024)).toBe('/api/v1/items/7/pages/12?width=1024');
	});
});

describe('GET pages', () => {
	it('returns the list in the server order', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({
				count: 2,
				pages: [
					{ index: 0, name: '001.jpg', width: 800, height: 1200 },
					{ index: 1, name: '002.jpg', width: null, height: null }
				]
			})
		);
		vi.stubGlobal('fetch', fetchFn);
		const pages = await getPages(5);
		expect(pages.map((p) => p.name)).toEqual(['001.jpg', '002.jpg']);
		expect(String(fetchFn.mock.calls[0][0])).toBe('/api/v1/items/5/pages');
	});

	it('is an empty list when the server sends no pages', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => json({ count: 0 }))
		);
		expect(await getPages(5)).toEqual([]);
	});

	it('fails with an ApiError', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => json({ error: 'not_found', message: 'No such item.' }, 404))
		);
		await expect(getPages(5)).rejects.toMatchObject({ status: 404, code: 'not_found' });
	});
});

describe('series', () => {
	it('lists series with the filter in the query', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({ items: [{ id: 1, name: 'Berserk', work_count: 41 }], total: 1, limit: 48, offset: 0 })
		);
		vi.stubGlobal('fetch', fetchFn);
		const page = await listSeries({ q: 'ber', libraryId: 2, limit: 48, offset: 0 });
		expect(page.total).toBe(1);
		expect(page.items[0].name).toBe('Berserk');
		expect(String(fetchFn.mock.calls[0][0])).toBe(
			'/api/v1/series?limit=48&offset=0&q=ber&library_id=2'
		);
	});

	it('also takes a bare array', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => json([{ id: 1, name: 'A', work_count: 2 }]))
		);
		expect(await listSeries()).toMatchObject({ total: 1, items: [{ id: 1 }] });
	});

	it('gets a series with its works, empty if the server sends none', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => json({ id: 1, name: 'A', work_count: 0 }))
		);
		expect((await getSeries(1)).works).toEqual([]);
	});

	it('finds the work whose cover stands for the series', () => {
		const base = { id: 1, name: 'A', work_count: 1 };
		expect(seriesCoverWorkId({ ...base, cover_work_id: 9 })).toBe(9);
		expect(seriesCoverWorkId({ ...base, cover_url: '/api/v1/works/12/cover' })).toBe(12);
		expect(seriesCoverWorkId({ ...base, cover_url: null })).toBeNull();
		expect(seriesCoverWorkId(base)).toBeNull();
	});
});

describe('reading direction', () => {
	it('patches reading_direction on the work', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () => json({ id: 3, reading_direction: 'rtl' }));
		await setReadingDirection(3, 'rtl', createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
		const request = fetchFn.mock.calls[0][0] as Request;
		expect(request.method).toBe('PATCH');
		expect(new URL(request.url).pathname).toBe('/api/v1/works/3');
		expect(await request.json()).toEqual({ reading_direction: 'rtl' });
		expect(request.headers.get('X-Requested-With')).toBe('moreader');
	});

	it('explains a 400 from a server that does not know the field yet', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({ error: 'bad_request', message: 'unknown field `reading_direction`' }, 400)
		);
		const call = setReadingDirection(3, 'rtl', createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
		await expect(call).rejects.toBeInstanceOf(ApiError);
		await expect(call).rejects.toMatchObject({
			status: 400,
			message: 'This server cannot change the reading direction yet.'
		});
	});

	it('lets other errors through', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({ error: 'forbidden', message: 'Admins only.' }, 403)
		);
		await expect(
			setReadingDirection(3, 'ltr', createApi({ fetch: fetchFn, baseUrl: 'http://t' }))
		).rejects.toMatchObject({ status: 403, message: 'Admins only.' });
	});
});
