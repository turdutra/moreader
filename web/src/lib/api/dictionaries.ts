// Installing and removing offline dictionaries (admin only; ADR 0020, amendment). Looking words up
// is in reader2.ts.
import { api, call, type Api } from './client';
import type { components } from './schema';

export type InstalledDictionary = components['schemas']['DictionaryInfo'];
export type DictionarySetup = components['schemas']['DictionarySetup'];
export type DictionaryChoice = components['schemas']['DictionaryChoice'];
export type DictionaryJob = components['schemas']['DictionaryJob'];
export type StartDictionaryJob = components['schemas']['StartDictionaryJob'];

export const listInstalledDictionaries = (client: Api = api): Promise<InstalledDictionary[]> =>
	call(client.GET('/api/v1/dictionaries'));

export const getDictionarySetup = (client: Api = api): Promise<DictionarySetup> =>
	call(client.GET('/api/v1/dictionary-jobs'));

export const startDictionaryJob = (
	body: StartDictionaryJob,
	client: Api = api
): Promise<DictionaryJob> => call(client.POST('/api/v1/dictionary-jobs', { body }));

export const cancelDictionaryJob = (client: Api = api): Promise<DictionaryJob> =>
	call(client.DELETE('/api/v1/dictionary-jobs'));

export const deleteDictionary = async (lang: string, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/dictionaries/{lang}', { params: { path: { lang } } }));
};
