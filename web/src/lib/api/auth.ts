// Accounts: setup, login, logout, current user, own password and devices (sessions).
import { ApiError, api, call, type Api } from './client';
import type { components } from './schema';

export type UserInfo = components['schemas']['UserInfo'];
export type LoginResponse = components['schemas']['LoginResponse'];
export type DeviceInfo = components['schemas']['DeviceInfo'];
export type Role = components['schemas']['Role'];

export interface Credentials {
	username: string;
	password: string;
}

/** What the first-run setup sends: the account and the server's one-time code. */
export interface SetupDetails extends Credentials {
	setup_code: string;
}

/** POST /api/v1/auth/login. The session cookie is set by the server. */
export async function login(credentials: Credentials, client: Api = api): Promise<UserInfo> {
	const body = await call(client.POST('/api/v1/auth/login', { body: credentials }));
	return body.user;
}

/** POST /api/v1/setup: create the first admin (only while there are no users); signs in. */
export async function setup(details: SetupDetails, client: Api = api): Promise<UserInfo> {
	const body = await call(client.POST('/api/v1/setup', { body: details }));
	return body.user;
}

export async function logout(client: Api = api): Promise<void> {
	await call(client.POST('/api/v1/auth/logout'));
}

/** GET /api/v1/auth/me; `null` when nobody is signed in. */
export async function getMe(client: Api = api): Promise<UserInfo | null> {
	try {
		return await call(client.GET('/api/v1/auth/me'));
	} catch (e) {
		if (e instanceof ApiError && e.status === 401) return null;
		throw e;
	}
}

export async function changePassword(
	current: string,
	next: string,
	client: Api = api
): Promise<void> {
	await call(client.PUT('/api/v1/auth/password', { body: { current, new: next } }));
}

export async function listDevices(client: Api = api): Promise<DeviceInfo[]> {
	return call(client.GET('/api/v1/auth/devices'));
}

export async function deleteDevice(id: number, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/auth/devices/{id}', { params: { path: { id } } }));
}

/** Sign out all your devices; with `keepCurrent`, all but this one. */
export async function signOutDevices(keepCurrent: boolean, client: Api = api): Promise<void> {
	await call(
		client.DELETE('/api/v1/auth/devices', { params: { query: { keep_current: keepCurrent } } })
	);
}
