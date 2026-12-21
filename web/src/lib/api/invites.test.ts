import { describe, expect, it, vi } from 'vitest';
import { createApi, ApiError } from './client';
import {
	appInviteLink,
	checkInvite,
	createInvite,
	inviteLink,
	redeemInvite,
	revokeInvite
} from './invites';

function jsonFetch(body: unknown, status = 200) {
	return vi.fn<typeof fetch>(
		async () =>
			new Response(status === 204 ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);
}

const client = (fetchFn: ReturnType<typeof jsonFetch>, onUnauthorized?: () => void) =>
	createApi({ fetch: fetchFn, baseUrl: 'http://test', onUnauthorized });
const sent = (fetchFn: ReturnType<typeof jsonFetch>) => fetchFn.mock.calls[0][0] as Request;
const path = (fetchFn: ReturnType<typeof jsonFetch>) => new URL(sent(fetchFn).url).pathname;

describe('invites API', () => {
	it('creates and revokes', async () => {
		const made = jsonFetch({ id: 3, code: 'abc', path: '/invite/abc' }, 201);
		await createInvite({ expires_in_days: 7, max_age_rating: 'Teen' }, client(made));
		expect(path(made)).toBe('/api/v1/invites');
		expect(await sent(made).json()).toEqual({ expires_in_days: 7, max_age_rating: 'Teen' });

		const gone = jsonFetch(null, 204);
		await revokeInvite(3, client(gone));
		expect(sent(gone).method).toBe('DELETE');
		expect(path(gone)).toBe('/api/v1/invites/3');
	});

	it('sends the code in the body, never in the URL', async () => {
		const checked = jsonFetch({ expires_at: 1 });
		await checkInvite('s3cret', client(checked));
		expect(sent(checked).url).not.toContain('s3cret');
		expect(await sent(checked).json()).toEqual({ code: 's3cret' });

		const redeemed = jsonFetch({ token: 't', user: { id: 2, username: 'kid', role: 'user' } }, 201);
		const user = await redeemInvite(
			{ code: 's3cret', username: 'kid', password: 'long enough' },
			client(redeemed)
		);
		expect(user.username).toBe('kid');
		expect(sent(redeemed).url).not.toContain('s3cret');
		expect(path(redeemed)).toBe('/api/v1/invite/redeem');
	});

	it('reports a dead code as an error', async () => {
		const dead = jsonFetch({ error: 'not_found', message: 'gone' }, 404);
		await expect(checkInvite('x', client(dead))).rejects.toMatchObject({
			status: 404,
			code: 'not_found'
		} satisfies Partial<ApiError>);
	});

	it('builds the links', () => {
		expect(inviteLink('https://nas.example', '/invite/a-_1')).toBe(
			'https://nas.example/invite/a-_1'
		);
		expect(appInviteLink('http://nas:8080', 'a-_1')).toBe(
			'moreader://invite?server=http%3A%2F%2Fnas%3A8080&code=a-_1'
		);
	});
});
