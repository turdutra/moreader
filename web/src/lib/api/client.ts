// Typed API client. Types come from schema.d.ts (generated from openapi.json, never edit it).
//
// Every request sends the session cookie and `X-Requested-With: moreader` (the server rejects
// cookie-authenticated writes without it, `csrf`). Errors become `ApiError`; a 401 on a call that
// needs a session calls the unauthorized handler (the app clears its session and the layout
// redirects to /login).
import createClient from 'openapi-fetch';
import type { components, paths } from './schema';

export type Api = ReturnType<typeof createApi>;
export type ErrorBody = components['schemas']['ErrorBody'];

/** Sent on every request (CSRF protection for cookie sessions). */
export const CSRF_HEADERS = { 'X-Requested-With': 'moreader' } as const;

/** Calls whose 401 means "bad credentials" or "no session yet", not "the session expired". */
const UNAUTHORIZED_EXEMPT: ReadonlySet<string> = new Set([
	'/api/v1/auth/login',
	'/api/v1/setup',
	'/api/v1/auth/me',
	'/api/v1/info'
]);

/** An error answer from the server (or `status` 0 when the server cannot be reached). */
export class ApiError extends Error {
	readonly status: number;
	/** Stable machine-readable code from the body, e.g. `invalid_credentials`; `network` if none. */
	readonly code: string;
	/** Seconds to wait before retrying (`Retry-After`), if the server said so. */
	readonly retryAfter: number | null;

	constructor(status: number, code: string, message: string, retryAfter: number | null = null) {
		super(message);
		this.name = 'ApiError';
		this.status = status;
		this.code = code;
		this.retryAfter = retryAfter;
	}
}

/** Parse a `Retry-After` header: delay in seconds or an HTTP date. */
export function parseRetryAfter(value: string | null, now: number = Date.now()): number | null {
	if (value === null || value.trim() === '') return null;
	const trimmed = value.trim();
	if (/^\d+$/.test(trimmed)) return Number(trimmed);
	const date = Date.parse(trimmed);
	if (Number.isNaN(date)) return null;
	return Math.max(0, Math.ceil((date - now) / 1000));
}

function isErrorBody(value: unknown): value is ErrorBody {
	return (
		typeof value === 'object' &&
		value !== null &&
		typeof (value as ErrorBody).error === 'string' &&
		typeof (value as ErrorBody).message === 'string'
	);
}

/** Build an `ApiError` from a failed response and its (already parsed) body. */
export function toApiError(response: Response, body: unknown): ApiError {
	const retryAfter = parseRetryAfter(response.headers.get('Retry-After'));
	if (isErrorBody(body)) return new ApiError(response.status, body.error, body.message, retryAfter);
	const fallback = response.statusText || `HTTP ${response.status}`;
	return new ApiError(response.status, 'unknown', fallback, retryAfter);
}

/** Result of an openapi-fetch call. */
interface Result<D> {
	data?: D;
	error?: unknown;
	response: Response;
}

/** Return the data of a call, or throw an `ApiError` (also when the network fails). */
export async function call<D>(request: Promise<Result<D>>): Promise<D> {
	let result: Result<D>;
	try {
		result = await request;
	} catch (e) {
		if (e instanceof ApiError) throw e;
		throw new ApiError(0, 'network', 'Cannot reach the server.');
	}
	if (!result.response.ok) throw toApiError(result.response, result.error);
	return result.data as D;
}

export interface ApiOptions {
	baseUrl?: string;
	fetch?: typeof fetch;
	/** Called on a 401 from a call that needs a session. */
	onUnauthorized?: () => void;
}

/** Build a client. `baseUrl` is empty in the browser (same origin) and in dev (Vite proxy). */
export function createApi(options: ApiOptions = {}) {
	const fetchFn = options.fetch ?? ((...args: Parameters<typeof fetch>) => fetch(...args));
	const client = createClient<paths>({
		baseUrl: options.baseUrl ?? '',
		fetch: fetchFn,
		credentials: 'include',
		headers: { ...CSRF_HEADERS }
	});
	client.use({
		onResponse({ response, schemaPath }) {
			if (response.status === 401 && !UNAUTHORIZED_EXEMPT.has(schemaPath)) {
				options.onUnauthorized?.();
			}
			return undefined;
		}
	});
	return client;
}

let unauthorizedHandler: (() => void) | null = null;

/** The app registers what happens on an expired session (see session.svelte.ts). */
export function setUnauthorizedHandler(handler: (() => void) | null): void {
	unauthorizedHandler = handler;
}

/** The client the app uses. */
export const api: Api = createApi({ onUnauthorized: () => unauthorizedHandler?.() });

/**
 * GET a JSON endpoint that is not in the generated client (yet), with the same headers, error
 * mapping and 401 handling as `api`.
 */
export async function getJson<T>(
	path: string,
	options: { fetch?: typeof fetch; onUnauthorized?: () => void } = {}
): Promise<T> {
	const fetchFn = options.fetch ?? ((...args: Parameters<typeof fetch>) => fetch(...args));
	const onUnauthorized = options.onUnauthorized ?? (() => unauthorizedHandler?.());
	let response: Response;
	try {
		response = await fetchFn(path, {
			credentials: 'include',
			headers: { ...CSRF_HEADERS, Accept: 'application/json' }
		});
	} catch {
		throw new ApiError(0, 'network', 'Cannot reach the server.');
	}
	if (response.status === 401) onUnauthorized();
	if (!response.ok) {
		const body: unknown = await response.json().catch(() => undefined);
		throw toApiError(response, body);
	}
	return (await response.json()) as T;
}

/** What `requestJson` needs besides the request itself (tests pass a fake `fetch`). */
export interface HttpOptions {
	fetch?: typeof fetch;
	onUnauthorized?: () => void;
}

/**
 * Send a JSON request to an endpoint that is not in the generated client (yet), with the same
 * headers, error mapping and 401 handling as `api`. An empty answer (204) gives `undefined`.
 */
export async function requestJson<T>(
	method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE',
	path: string,
	body?: unknown,
	options: HttpOptions = {}
): Promise<T> {
	const fetchFn = options.fetch ?? ((...args: Parameters<typeof fetch>) => fetch(...args));
	const onUnauthorized = options.onUnauthorized ?? (() => unauthorizedHandler?.());
	const headers: Record<string, string> = { ...CSRF_HEADERS, Accept: 'application/json' };
	if (body !== undefined) headers['Content-Type'] = 'application/json';
	let response: Response;
	try {
		response = await fetchFn(path, {
			method,
			credentials: 'include',
			headers,
			body: body === undefined ? undefined : JSON.stringify(body)
		});
	} catch {
		throw new ApiError(0, 'network', 'Cannot reach the server.');
	}
	if (response.status === 401) onUnauthorized();
	if (!response.ok) {
		const parsed: unknown = await response.json().catch(() => undefined);
		throw toApiError(response, parsed);
	}
	if (response.status === 204) return undefined as T;
	const text = await response.text();
	return (text === '' ? undefined : JSON.parse(text)) as T;
}
