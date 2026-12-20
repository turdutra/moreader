import { describe, expect, it, vi } from 'vitest';
import { createApi } from './client';
import { getProgress, listContinue, putProgress, type ProgressInfo } from './progress';

const respond = (body: unknown, status = 200) =>
	vi.fn<typeof fetch>(
		async () =>
			new Response(JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);

const row: ProgressInfo = {
	item_id: 4,
	locator: { href: 'ch1.xhtml', locations: { progression: 0.2 } },
	percent: 20,
	position_s: null,
	updated_at: 100,
	changed_at: 101,
	device_id: 1
};

const body = { locator: row.locator, percent: 20, updated_at: 100 };

describe('progress API', () => {
	it('putProgress sends the position with the CSRF header and returns the stored row', async () => {
		const fetchFn = respond(row);
		const result = await putProgress(4, body, createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
		expect(result).toEqual({ kind: 'stored', progress: row });
		const request = fetchFn.mock.calls[0][0] as Request;
		expect(request.method).toBe('PUT');
		expect(new URL(request.url).pathname).toBe('/api/v1/items/4/progress');
		expect(request.headers.get('x-requested-with')).toBe('moreader');
		expect(await request.json()).toEqual(body);
	});

	it('a 409 is a normal answer: the stale write and the row the server keeps', async () => {
		const newer = { ...row, percent: 60, updated_at: 500 };
		const conflict = {
			error: 'stale_progress',
			message: 'The server has a newer position for this item.',
			current: newer
		};
		const result = await putProgress(
			4,
			body,
			createApi({ fetch: respond(conflict, 409), baseUrl: 'http://t' })
		);
		expect(result).toEqual({ kind: 'stale', current: newer });
	});

	it('other failures throw, so the save queue retries', async () => {
		const api = (status: number) =>
			createApi({
				fetch: respond({ error: 'x', message: 'nope' }, status),
				baseUrl: 'http://t'
			});
		await expect(putProgress(4, body, api(500))).rejects.toMatchObject({ status: 500 });
		await expect(putProgress(4, body, api(400))).rejects.toMatchObject({ status: 400 });
		const offline = vi.fn<typeof fetch>(async () => {
			throw new TypeError('Failed to fetch');
		});
		await expect(
			putProgress(4, body, createApi({ fetch: offline, baseUrl: 'http://t' }))
		).rejects.toMatchObject({ status: 0, code: 'network' });
	});

	it('getProgress is null when the book was not started', async () => {
		const none = await getProgress(4, createApi({ fetch: respond(null), baseUrl: 'http://t' }));
		expect(none).toBeNull();
		const some = await getProgress(4, createApi({ fetch: respond(row), baseUrl: 'http://t' }));
		expect(some).toEqual(row);
	});

	it('listContinue asks for a limit', async () => {
		const fetchFn = respond([]);
		await listContinue(5, createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
		const url = new URL((fetchFn.mock.calls[0][0] as Request).url);
		expect(url.pathname).toBe('/api/v1/continue');
		expect(url.searchParams.get('limit')).toBe('5');
	});
});
