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
	it('returns the name and version from /api/v1/info', async () => {
		const api = createApi(jsonFetch({ name: 'moreader', version: '0.1.0' }), 'http://test');
		expect(await getServerInfo(api)).toEqual({ name: 'moreader', version: '0.1.0' });
	});

	it('throws when the server answers with an error', async () => {
		const api = createApi(jsonFetch({ message: 'boom' }, 500), 'http://test');
		await expect(getServerInfo(api)).rejects.toThrow(/500/);
	});
});
