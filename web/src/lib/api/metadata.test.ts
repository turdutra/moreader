import { describe, expect, it, vi } from 'vitest';
import { createApi } from './client';
import { getInboxCount, mergeWorks, searchCandidates, uploadCover } from './metadata';

function jsonFetch(body: unknown, status = 200) {
	return vi.fn<typeof fetch>(
		async () =>
			new Response(status === 204 ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);
}

function sent(fetchFn: ReturnType<typeof jsonFetch>): Request {
	return fetchFn.mock.calls[0][0] as Request;
}

describe('metadata API', () => {
	it('asks only for the total when counting the inbox', async () => {
		const fetchFn = jsonFetch({ total: 7, limit: 0, offset: 0, items: [] });
		const count = await getInboxCount(createApi({ fetch: fetchFn, baseUrl: 'http://test' }));
		expect(count).toBe(7);
		const url = new URL(sent(fetchFn).url);
		expect(url.pathname).toBe('/api/v1/inbox');
		expect(url.searchParams.get('limit')).toBe('0');
	});

	it('leaves empty search fields out so the work’s own are used', async () => {
		const fetchFn = jsonFetch({ candidates: [], errors: [] });
		await searchCandidates(
			3,
			' Dune ',
			'  ',
			createApi({ fetch: fetchFn, baseUrl: 'http://test' })
		);
		const url = new URL(sent(fetchFn).url);
		expect(url.pathname).toBe('/api/v1/works/3/candidates');
		expect(url.searchParams.get('q')).toBe('Dune');
		expect(url.searchParams.has('author')).toBe(false);
	});

	it('uploads a cover as multipart form data with the CSRF header', async () => {
		const fetchFn = jsonFetch({ id: 3, title: 'Dune' });
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test' });
		const file = new File([new Uint8Array([1, 2, 3])], 'cover.png', { type: 'image/png' });
		await uploadCover(3, file, api);
		const request = sent(fetchFn);
		expect(request.method).toBe('POST');
		expect(new URL(request.url).pathname).toBe('/api/v1/works/3/cover');
		expect(request.headers.get('X-Requested-With')).toBe('moreader');
		expect(request.headers.get('Content-Type')).toMatch(/^multipart\/form-data; boundary=/);
		const form = await request.formData();
		expect((form.get('file') as File).name).toBe('cover.png');
	});

	it('merges with a JSON body', async () => {
		const fetchFn = jsonFetch({ id: 1, title: 'Dune' });
		await mergeWorks(1, [2, 3], createApi({ fetch: fetchFn, baseUrl: 'http://test' }));
		const request = sent(fetchFn);
		expect(new URL(request.url).pathname).toBe('/api/v1/works/merge');
		expect(await request.json()).toEqual({ into: 1, from: [2, 3] });
	});
});
