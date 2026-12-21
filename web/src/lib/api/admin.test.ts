import { describe, expect, it, vi } from 'vitest';
import { listQuarantined, retryQuarantined, scanLibrary, updateLibrary } from './admin';
import { createApi } from './client';

function jsonFetch(body: unknown, status = 200) {
	return vi.fn<typeof fetch>(
		async () =>
			new Response(status === 204 ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);
}

const client = (fetchFn: ReturnType<typeof jsonFetch>) =>
	createApi({ fetch: fetchFn, baseUrl: 'http://test' });
const sent = (fetchFn: ReturnType<typeof jsonFetch>) => fetchFn.mock.calls[0][0] as Request;

describe('admin API', () => {
	it('asks for a full scan only when told to', async () => {
		const plain = jsonFetch({ library_id: 2, status: 'requested' }, 202);
		await scanLibrary(2, false, client(plain));
		expect(new URL(sent(plain).url).pathname).toBe('/api/v1/libraries/2/scan');
		expect(new URL(sent(plain).url).searchParams.has('full')).toBe(false);

		const full = jsonFetch({ library_id: 2, status: 'requested' }, 202);
		await scanLibrary(2, true, client(full));
		expect(new URL(sent(full).url).searchParams.get('full')).toBe('true');
	});

	it('reads the set-aside files from the inbox and retries one', async () => {
		const file = { id: 9, path: 'a.pdf' };
		const list = jsonFetch({ total: 0, limit: 0, offset: 0, items: [], quarantined: [file] });
		expect(await listQuarantined(client(list))).toEqual([file]);
		expect(new URL(sent(list).url).searchParams.get('limit')).toBe('0');

		const retry = jsonFetch({ library_id: 1, status: 'requested' }, 202);
		await retryQuarantined(9, client(retry));
		expect(sent(retry).method).toBe('POST');
		expect(new URL(sent(retry).url).pathname).toBe('/api/v1/quarantine/9/retry');
	});

	it('turns the online lookups of a library off', async () => {
		const fetchFn = jsonFetch({ id: 1, metadata_lookups: false });
		await updateLibrary(1, { metadata_lookups: false }, client(fetchFn));
		expect(await sent(fetchFn).json()).toEqual({ metadata_lookups: false });
	});
});
