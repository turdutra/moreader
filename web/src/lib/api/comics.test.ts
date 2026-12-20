import { describe, expect, it, vi } from 'vitest';
import { createApi } from './client';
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

describe('page URLs', () => {
	it('builds the image URL, with or without a width', () => {
		expect(pageUrl(7, 0)).toBe('/api/v1/items/7/pages/0');
		expect(pageUrl(7, 12, 1024)).toBe('/api/v1/items/7/pages/12?width=1024');
	});
});

const clientWith = (fetchFn: typeof fetch) => createApi({ fetch: fetchFn, baseUrl: 'http://t' });
const path = (fetchFn: ReturnType<typeof vi.fn<typeof fetch>>) => {
	const url = new URL((fetchFn.mock.calls[0][0] as Request).url);
	return url.pathname + url.search;
};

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
		const pages = await getPages(5, clientWith(fetchFn));
		expect(pages.map((p) => p.name)).toEqual(['001.jpg', '002.jpg']);
		expect(path(fetchFn)).toBe('/api/v1/items/5/pages');
	});

	it('fails with an ApiError', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({ error: 'not_found', message: 'No such item.' }, 404)
		);
		await expect(getPages(5, clientWith(fetchFn))).rejects.toMatchObject({
			status: 404,
			code: 'not_found'
		});
	});
});

describe('series', () => {
	it('lists series with the filter in the query', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({
				items: [{ id: 1, name: 'Berserk', work_count: 41, finished_count: 0 }],
				total: 1,
				limit: 48,
				offset: 0
			})
		);
		const page = await listSeries(
			{ q: 'ber', libraryId: 2, limit: 48, offset: 0 },
			clientWith(fetchFn)
		);
		expect(page.total).toBe(1);
		expect(page.items[0].name).toBe('Berserk');
		expect(path(fetchFn)).toBe('/api/v1/series?limit=48&offset=0&q=ber&library_id=2');
	});

	it('gets a series with its works', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({ id: 1, name: 'A', work_count: 0, finished_count: 0, works: [] })
		);
		expect((await getSeries(1, clientWith(fetchFn))).works).toEqual([]);
		expect(path(fetchFn)).toBe('/api/v1/series/1');
	});

	it('finds the work whose cover stands for the series', () => {
		const base = { id: 1, name: 'A', work_count: 1, finished_count: 0 };
		expect(seriesCoverWorkId({ ...base, cover_work_id: 9 })).toBe(9);
		expect(seriesCoverWorkId({ ...base, cover_url: '/api/v1/works/12/cover' })).toBe(12);
		expect(seriesCoverWorkId({ ...base, cover_url: undefined })).toBeNull();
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

	it('lets other errors through', async () => {
		const fetchFn = vi.fn<typeof fetch>(async () =>
			json({ error: 'forbidden', message: 'Admins only.' }, 403)
		);
		await expect(
			setReadingDirection(3, 'ltr', createApi({ fetch: fetchFn, baseUrl: 'http://t' }))
		).rejects.toMatchObject({ status: 403, message: 'Admins only.' });
	});
});
