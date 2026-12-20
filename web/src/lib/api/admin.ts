// Admin: users and libraries, and the scan status of a library.
import { api, call, getJson, ApiError, type Api } from './client';
import type { components } from './schema';

export type UserDetail = components['schemas']['UserDetail'];
export type LibraryInfo = components['schemas']['LibraryInfo'];
export type LibraryKind = components['schemas']['LibraryKind'];
export type Role = components['schemas']['Role'];

export const listUsers = (client: Api = api): Promise<UserDetail[]> =>
	call(client.GET('/api/v1/users'));

export const createUser = (
	body: { username: string; password: string; role: Role },
	client: Api = api
): Promise<UserDetail> => call(client.POST('/api/v1/users', { body }));

export const deleteUser = async (id: number, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/users/{id}', { params: { path: { id } } }));
};

export const listLibraries = (client: Api = api): Promise<LibraryInfo[]> =>
	call(client.GET('/api/v1/libraries'));

export const createLibrary = (
	body: { name: string; root: string; kind_hint?: LibraryKind },
	client: Api = api
): Promise<LibraryInfo> => call(client.POST('/api/v1/libraries', { body }));

export const updateLibrary = (
	id: number,
	body: { name?: string; root?: string; kind_hint?: LibraryKind },
	client: Api = api
): Promise<LibraryInfo> =>
	call(client.PATCH('/api/v1/libraries/{id}', { params: { path: { id } }, body }));

export const deleteLibrary = async (id: number, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/libraries/{id}', { params: { path: { id } } }));
};

export const scanLibrary = async (id: number, client: Api = api): Promise<void> => {
	await call(client.POST('/api/v1/libraries/{id}/scan', { params: { path: { id } } }));
};

export type ScanState = 'idle' | 'queued' | 'running';

/** What the scan-status endpoint answers (agreed shape; the server side is built in parallel). */
export interface ScanStatus {
	state: ScanState;
	/** Unix seconds (or an ISO string), null before the first scan. */
	last_started: number | string | null;
	last_finished: number | string | null;
	/** Counts of the last scan, e.g. `{added: 3, updated: 0, missing: 1}`, or a text. */
	last_summary: Record<string, unknown> | string | null;
	last_error: string | null;
}

/**
 * GET /api/v1/libraries/{id}/scan.
 * TODO: this endpoint is not in openapi.json yet. When it is, switch to the generated client
 * (`client.GET('/api/v1/libraries/{id}/scan')`) and delete `ScanStatus` above.
 * Returns `null` when the server does not have the endpoint (404/405), so the UI degrades.
 */
export async function getScanStatus(
	id: number,
	options: { fetch?: typeof fetch } = {}
): Promise<ScanStatus | null> {
	try {
		return await getJson<ScanStatus>(`/api/v1/libraries/${id}/scan`, options);
	} catch (e) {
		if (e instanceof ApiError && (e.status === 404 || e.status === 405)) return null;
		throw e;
	}
}
