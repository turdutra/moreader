// Typed API client. Types come from schema.d.ts (generated from openapi.json, never edit it).
//
// Every request sends the session cookie and `X-Requested-With: moreader` (the server rejects
// cookie-authenticated writes without it, `csrf`). Errors become `ApiError`; a 401 on a call that
// needs a session calls the unauthorized handler (the app clears its session and the layout
// redirects to /login).
import { t } from '../i18n/index.svelte';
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
	'/api/v1/invite/check',
	'/api/v1/invite/redeem',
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
		throw new ApiError(0, 'network', t('common.error.cannotReach'));
	}
	if (!result.response.ok) throw toApiError(result.response, result.error);
	return result.data as D;
}

export interface ApiOptions {
	baseUrl?: string;
	fetch?: typeof fetch;
	/** Called on a 401 from a call that needs a session. */
	onUnauthorized?: () => void;
	/** The session is not this page's any more: nothing is sent with it. */
	taken?: () => boolean;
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
		onRequest({ schemaPath }) {
			if (!UNAUTHORIZED_EXEMPT.has(schemaPath) && options.taken?.()) {
				throw new ApiError(401, 'unauthorized', t('common.serverError.unauthorized'));
			}
			return undefined;
		},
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
let takenHandler: (() => boolean) | null = null;

/** The app registers what happens on an expired session (see session.svelte.ts). */
export function setUnauthorizedHandler(handler: (() => void) | null): void {
	unauthorizedHandler = handler;
}

/** The app registers how it is known that somebody else signed in with this browser. */
export function setTakenHandler(handler: (() => boolean) | null): void {
	takenHandler = handler;
}

/** For what does not go through the client (a book's file): it was answered with 401. */
export const sessionEnded = (): void => unauthorizedHandler?.();

/** For what does not go through the client: may it be sent with this browser's session? */
export const sessionTaken = (): boolean => takenHandler?.() ?? false;

/** The client the app uses. */
export const api: Api = createApi({ onUnauthorized: sessionEnded, taken: sessionTaken });
