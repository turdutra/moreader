import { describe, expect, it, vi } from 'vitest';
import { appUrls, createAppPassword, deleteAppPassword, listAppPasswords } from './appPasswords';
import { createApi } from './client';

const json = (body: unknown, status = 200) =>
	vi.fn<typeof fetch>(
		async () =>
			new Response(status === 204 ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);

describe('app passwords API', () => {
	it('lists them', async () => {
		const rows = [{ id: 1, name: 'Kobo', purpose: 'any', created_at: 1, last_used: null }];
		expect(await listAppPasswords(createApi({ fetch: json(rows), baseUrl: 'http://t' }))).toEqual(
			rows
		);
	});

	it('creates one and returns the secret', async () => {
		const created = {
			id: 2,
			name: 'Kobo',
			purpose: 'kosync',
			created_at: 1,
			last_used: null,
			username: 'arthur',
			secret: 'abcdefghjkmnpqrstuvw'
		};
		const fetchFn = json(created, 201);
		const got = await createAppPassword(
			{ name: 'Kobo', purpose: 'kosync' },
			createApi({ fetch: fetchFn, baseUrl: 'http://t' })
		);
		expect(got.secret).toBe('abcdefghjkmnpqrstuvw');
		const request = fetchFn.mock.calls[0][0] as Request;
		expect(request.method).toBe('POST');
		expect(new URL(request.url).pathname).toBe('/api/v1/auth/app-passwords');
		expect(await request.json()).toEqual({ name: 'Kobo', purpose: 'kosync' });
	});

	it('revokes one', async () => {
		const fetchFn = json(null, 204);
		await deleteAppPassword(3, createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
		const request = fetchFn.mock.calls[0][0] as Request;
		expect(request.method).toBe('DELETE');
		expect(new URL(request.url).pathname).toBe('/api/v1/auth/app-passwords/3');
	});

	it('builds the URLs for the apps from the address of the server', () => {
		expect(appUrls('http://truenas:8080')).toEqual({
			opds: 'http://truenas:8080/opds',
			kosync: 'http://truenas:8080/koreader'
		});
		expect(appUrls('https://books.example.ts.net/').opds).toBe('https://books.example.ts.net/opds');
	});
});
