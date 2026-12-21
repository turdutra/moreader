// App passwords: secrets for third-party apps (OPDS readers, KOReader sync).
import type { MessageKey } from '../i18n/index.svelte';
import { api, call, type Api } from './client';
import type { components } from './schema';

export type AppPasswordInfo = components['schemas']['AppPasswordInfo'];
export type CreatedAppPassword = components['schemas']['CreatedAppPassword'];
export type AppPurpose = components['schemas']['AppPurpose'];

export const listAppPasswords = (client: Api = api): Promise<AppPasswordInfo[]> =>
	call(client.GET('/api/v1/auth/app-passwords'));

/** The answer holds the secret; the server shows it only this once. */
export const createAppPassword = (
	body: { name: string; purpose: AppPurpose },
	client: Api = api
): Promise<CreatedAppPassword> => call(client.POST('/api/v1/auth/app-passwords', { body }));

export const deleteAppPassword = async (id: number, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/auth/app-passwords/{id}', { params: { path: { id } } }));
};

/** The addresses to type into third-party apps, for a server reached at `origin`. */
export function appUrls(origin: string): { opds: string; kosync: string } {
	const base = origin.replace(/\/+$/, '');
	return { opds: `${base}/opds`, kosync: `${base}/koreader` };
}

/** What an app password may be used for, in words. */
export const PURPOSE_LABELS: Record<AppPurpose, MessageKey> = {
	any: 'web.appPasswords.any',
	opds: 'web.appPasswords.opds',
	kosync: 'web.appPasswords.kosync'
};
