// Admin: users and libraries, and the scan status of a library.
import { api, call, type Api } from './client';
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

export type SignedOut = components['schemas']['SignedOut'];

/** Set another user's password; their sessions end, their app passwords only if asked. */
export const resetUserPassword = (
	id: number,
	body: { password: string; revoke_app_passwords: boolean },
	client: Api = api
): Promise<SignedOut> =>
	call(client.POST('/api/v1/users/{id}/password', { params: { path: { id } }, body }));

/** Sign another user out on all their devices. */
export const signOutUser = (
	id: number,
	body: { revoke_app_passwords: boolean },
	client: Api = api
): Promise<SignedOut> =>
	call(client.POST('/api/v1/users/{id}/sign-out', { params: { path: { id } }, body }));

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

export type ScanStatus = components['schemas']['ScanStatus'];
export type ScanState = components['schemas']['ScanState'];
export type ScanCounts = components['schemas']['ScanCounts'];

/** Where the scan of a library stands (kept in memory by the server: empty after a restart). */
export const getScanStatus = (id: number, client: Api = api): Promise<ScanStatus> =>
	call(client.GET('/api/v1/libraries/{id}/scan', { params: { path: { id } } }));
