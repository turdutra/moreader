// The account's settings, which follow it to every device (ADR 0025).
import { api, call, type Api } from './client';
import type { components } from './schema';

export type AccountSettings = components['schemas']['AccountSettings'];
export type SettingsPatch = components['schemas']['UpdateSettingsRequest'];

export const getSettings = (client: Api = api): Promise<AccountSettings> =>
	call(client.GET('/api/v1/me/settings'));

export const updateSettings = (body: SettingsPatch, client: Api = api): Promise<AccountSettings> =>
	call(client.PATCH('/api/v1/me/settings', { body }));
