import { describe, expect, it, vi } from 'vitest';
import { ApiError, call, createApi, parseRetryAfter } from './client';
import { getServerInfo } from './info';
import { getMe, login } from './auth';
import { getScanStatus } from './admin';

function jsonFetch(body: unknown, status = 200, headers: Record<string, string> = {}) {
	return vi.fn<typeof fetch>(
		async () =>
			new Response(status === 204 ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json', ...headers }
			})
	);
}

/** The Request openapi-fetch gave to fetch. */
function sentRequest(fetchFn: ReturnType<typeof jsonFetch>): Request {
	return fetchFn.mock.calls[0][0] as Request;
}

describe('createApi', () => {
	it('sends the CSRF header and credentials on every request', async () => {
		const fetchFn = jsonFetch({ name: 'moreader', version: '1', setup_required: false });
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test' });
		await getServerInfo(api);
		const request = sentRequest(fetchFn);
		expect(request.headers.get('X-Requested-With')).toBe('moreader');
		expect(request.credentials).toBe('include');
	});

	it('also sends the CSRF header on writes', async () => {
		const fetchFn = jsonFetch({ token: 't', user: { id: 1, username: 'a', role: 'admin' } });
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test' });
		const user = await login({ username: 'a', password: 'secret-pass' }, api);
		const request = sentRequest(fetchFn);
		expect(request.method).toBe('POST');
		expect(request.headers.get('X-Requested-With')).toBe('moreader');
		expect(await request.json()).toEqual({ username: 'a', password: 'secret-pass' });
		expect(user.username).toBe('a');
	});

	it('maps an error answer to an ApiError with code, message and Retry-After', async () => {
		const fetchFn = jsonFetch({ error: 'too_many_attempts', message: 'Slow down' }, 429, {
			'Retry-After': '42'
		});
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test' });
		const failure = await login({ username: 'a', password: 'b' }, api).catch((e: unknown) => e);
		expect(failure).toBeInstanceOf(ApiError);
		expect(failure).toMatchObject({
			status: 429,
			code: 'too_many_attempts',
			message: 'Slow down',
			retryAfter: 42
		});
	});

	it('maps a body that is not an error body to code "unknown"', async () => {
		const api = createApi({ fetch: jsonFetch({ oops: true }, 500), baseUrl: 'http://test' });
		const failure = await getServerInfo(api).catch((e: unknown) => e);
		expect(failure).toMatchObject({ status: 500, code: 'unknown' });
	});

	it('maps a network failure to an ApiError with status 0', async () => {
		const fetchFn = vi.fn(async () => {
			throw new TypeError('Failed to fetch');
		});
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test' });
		await expect(getServerInfo(api)).rejects.toMatchObject({ status: 0, code: 'network' });
	});

	it('calls onUnauthorized on a 401, except for login, setup, me and info', async () => {
		const unauthorized = { error: 'unauthorized', message: 'Not signed in' };
		const onUnauthorized = vi.fn();

		const expired = createApi({
			fetch: jsonFetch(unauthorized, 401),
			baseUrl: 'http://test',
			onUnauthorized
		});
		await call(expired.GET('/api/v1/auth/devices')).catch(() => undefined);
		expect(onUnauthorized).toHaveBeenCalledTimes(1);

		await login({ username: 'a', password: 'b' }, expired).catch(() => undefined);
		expect(await getMe(expired)).toBeNull();
		expect(onUnauthorized).toHaveBeenCalledTimes(1);
	});

	it('does not treat a 403 (wrong current password) as an expired session', async () => {
		const onUnauthorized = vi.fn();
		const api = createApi({
			fetch: jsonFetch({ error: 'wrong_password', message: 'Wrong' }, 403),
			baseUrl: 'http://test',
			onUnauthorized
		});
		await call(api.PUT('/api/v1/auth/password', { body: { current: 'x', new: 'yyyyyyyy' } })).catch(
			() => undefined
		);
		expect(onUnauthorized).not.toHaveBeenCalled();
	});

	it('returns undefined data for a 204', async () => {
		const api = createApi({ fetch: jsonFetch(null, 204), baseUrl: 'http://test' });
		await expect(call(api.POST('/api/v1/auth/logout'))).resolves.toBeUndefined();
	});
});

describe('parseRetryAfter', () => {
	it('reads seconds', () => expect(parseRetryAfter('120')).toBe(120));
	it('reads an HTTP date', () => {
		const now = Date.parse('2026-01-01T00:00:00Z');
		expect(parseRetryAfter('Thu, 01 Jan 2026 00:01:30 GMT', now)).toBe(90);
	});
	it('gives null when missing or unreadable', () => {
		expect(parseRetryAfter(null)).toBeNull();
		expect(parseRetryAfter('')).toBeNull();
		expect(parseRetryAfter('soon')).toBeNull();
	});
});

describe('getScanStatus', () => {
	it('reads the scan status with the generated client', async () => {
		const status = {
			state: 'running',
			last_started: 1,
			last_finished: null,
			last_summary: null,
			last_error: null
		};
		const fetchFn = jsonFetch(status);
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test' });
		await expect(getScanStatus(3, api)).resolves.toEqual(status);
		expect(new URL(sentRequest(fetchFn).url).pathname).toBe('/api/v1/libraries/3/scan');
	});

	it('fails with an ApiError (no silent fallback) when the server answers 404', async () => {
		const fetchFn = jsonFetch({ error: 'not_found', message: 'No such library.' }, 404);
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test' });
		await expect(getScanStatus(3, api)).rejects.toMatchObject({
			status: 404,
			code: 'not_found'
		});
	});

	it('sends nothing once the session of the browser is of somebody else', async () => {
		const fetchFn = jsonFetch({ id: 2, username: 'b', role: 'user' });
		const api = createApi({ fetch: fetchFn, baseUrl: 'http://test', taken: () => true });
		await expect(getScanStatus(1, api)).rejects.toMatchObject({ status: 401 });
		expect(fetchFn).not.toHaveBeenCalled();
		// Who it is may be asked.
		expect((await getMe(api))?.username).toBe('b');
	});
});
