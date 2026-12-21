// One-time invite links (ADR 0021): the admin's calls, and the two public ones of the page that
// creates the account.
import { api, call, type Api } from './client';
import type { UserInfo } from './auth';
import type { components } from './schema';

export type CreateInvite = components['schemas']['CreateInviteRequest'];
export type CreatedInvite = components['schemas']['CreatedInvite'];
export type InviteInfo = components['schemas']['InviteInfo'];

/** The lifetimes the server takes, in days. */
export const INVITE_DAYS: readonly number[] = [1, 7, 30];

export const createInvite = (body: CreateInvite, client: Api = api): Promise<CreatedInvite> =>
	call(client.POST('/api/v1/invites', { body }));

export const listInvites = (client: Api = api): Promise<InviteInfo[]> =>
	call(client.GET('/api/v1/invites'));

export const revokeInvite = async (id: number, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/invites/{id}', { params: { path: { id } } }));
};

/** Resolves while the code can be used; a 404 `ApiError` once it cannot. */
export const checkInvite = async (code: string, client: Api = api): Promise<void> => {
	await call(client.POST('/api/v1/invite/check', { body: { code } }));
};

/** Create the account; the server signs it in. */
export async function redeemInvite(
	body: { code: string; username: string; password: string },
	client: Api = api
): Promise<UserInfo> {
	const done = await call(client.POST('/api/v1/invite/redeem', { body }));
	return done.user;
}

/** The link to hand out: the server as this browser knows it, and the path the server made. */
export function inviteLink(origin: string, path: string): string {
	return `${origin}${path}`;
}

/** The deep link the Android app opens (it asks before doing anything with it). */
export function appInviteLink(origin: string, code: string): string {
	return `moreader://invite?server=${encodeURIComponent(origin)}&code=${encodeURIComponent(code)}`;
}
