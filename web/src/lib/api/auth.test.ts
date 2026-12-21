import { describe, expect, it, vi } from 'vitest';
import { resetUserPassword, signOutUser } from './admin';
import { changePassword, deleteDevice, getMe, listDevices, setup, signOutDevices } from './auth';
import { createApi } from './client';

const json = (body: unknown, status = 200) =>
	vi.fn<typeof fetch>(
		async () =>
			new Response(status === 204 ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);

describe('auth API', () => {
	it('getMe returns the user, or null when signed out', async () => {
		const user = { id: 1, username: 'arthur', role: 'admin' };
		expect(await getMe(createApi({ fetch: json(user), baseUrl: 'http://t' }))).toEqual(user);
		const out = json({ error: 'unauthorized', message: 'Not signed in' }, 401);
		expect(await getMe(createApi({ fetch: out, baseUrl: 'http://t' }))).toBeNull();
	});

	it('getMe still throws for other errors', async () => {
		const down = json({ error: 'internal', message: 'boom' }, 500);
		await expect(getMe(createApi({ fetch: down, baseUrl: 'http://t' }))).rejects.toMatchObject({
			status: 500
		});
	});

	it('changePassword sends current and new', async () => {
		const fetchFn = json(null, 204);
		await changePassword(
			'old-pass',
			'new-pass-1',
			createApi({ fetch: fetchFn, baseUrl: 'http://t' })
		);
		const request = fetchFn.mock.calls[0][0] as Request;
		expect(request.method).toBe('PUT');
		expect(await request.json()).toEqual({ current: 'old-pass', new: 'new-pass-1' });
	});

	it('lists and removes devices', async () => {
		const devices = [{ id: 2, name: 'Phone', created_at: 1, last_seen: 2, current: false }];
		expect(await listDevices(createApi({ fetch: json(devices), baseUrl: 'http://t' }))).toEqual(
			devices
		);
		const fetchFn = json(null, 204);
		await deleteDevice(2, createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
		const request = fetchFn.mock.calls[0][0] as Request;
		expect(request.method).toBe('DELETE');
		expect(new URL(request.url).pathname).toBe('/api/v1/auth/devices/2');
	});

	it('setup sends the setup code', async () => {
		const user = { id: 1, username: 'arthur', role: 'admin' };
		const fetchFn = json({ token: 't', user }, 201);
		const details = { username: 'arthur', password: 'pass-word', setup_code: 'ABCD-EFGH-JKMN' };
		await setup(details, createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
		const request = fetchFn.mock.calls[0][0] as Request;
		expect(await request.json()).toEqual(details);
	});

	it('signs out all devices, or all but this one', async () => {
		for (const keep of [true, false]) {
			const fetchFn = json(null, 204);
			await signOutDevices(keep, createApi({ fetch: fetchFn, baseUrl: 'http://t' }));
			const request = fetchFn.mock.calls[0][0] as Request;
			expect(request.method).toBe('DELETE');
			const url = new URL(request.url);
			expect(url.pathname).toBe('/api/v1/auth/devices');
			expect(url.searchParams.get('keep_current')).toBe(String(keep));
		}
	});

	it('resets a password and signs a user out as an admin', async () => {
		const done = { sessions: 2, app_passwords: 0 };
		const reset = json(done);
		const body = { password: 'new-pass-1', revoke_app_passwords: false };
		const api = createApi({ fetch: reset, baseUrl: 'http://t' });
		expect(await resetUserPassword(5, body, api)).toEqual(done);
		let request = reset.mock.calls[0][0] as Request;
		expect([request.method, new URL(request.url).pathname]).toEqual([
			'POST',
			'/api/v1/users/5/password'
		]);
		expect(await request.json()).toEqual(body);

		const out = json(done);
		await signOutUser(
			5,
			{ revoke_app_passwords: true },
			createApi({ fetch: out, baseUrl: 'http://t' })
		);
		request = out.mock.calls[0][0] as Request;
		expect(new URL(request.url).pathname).toBe('/api/v1/users/5/sign-out');
		expect(await request.json()).toEqual({ revoke_app_passwords: true });
	});
});
