import { describe, expect, it } from 'vitest';
import { createApi } from './client';
import { getServerInfo } from './info';

function jsonFetch(body: unknown, status = 200): typeof fetch {
	return async () =>
		new Response(JSON.stringify(body), {
			status,
			headers: { 'content-type': 'application/json' }
		});
}

describe('getServerInfo', () => {
	it('returns the server facts from /api/v1/info', async () => {
		const info = { name: 'moreader', version: '0.1.0', setup_required: true };
		const api = createApi({ fetch: jsonFetch(info), baseUrl: 'http://test' });
		expect(await getServerInfo(api)).toEqual(info);
	});

	it('throws an ApiError when the server answers with an error', async () => {
		const api = createApi({ fetch: jsonFetch({ message: 'boom' }, 500), baseUrl: 'http://test' });
		await expect(getServerInfo(api)).rejects.toMatchObject({ name: 'ApiError', status: 500 });
	});
});
