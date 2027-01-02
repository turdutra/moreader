// The words the reader looked up (ADR 0039 slice 7): `/api/v1/me/words`.
import { api, call, type Api } from './client';
import type { components } from './schema';

export type Word = components['schemas']['WordInfo'];
export type WordPage = components['schemas']['WordPage'];
export type NewWord = components['schemas']['CreateWordRequest'];

export function listWords(
	query: { q?: string; known?: boolean; limit?: number; offset?: number },
	client: Api = api
): Promise<WordPage> {
	return call(client.GET('/api/v1/me/words', { params: { query } }));
}

export function saveWord(body: NewWord, client: Api = api): Promise<Word> {
	return call(client.POST('/api/v1/me/words', { body }));
}

export function setWordKnown(id: string, known: boolean, client: Api = api): Promise<Word> {
	return call(client.PATCH('/api/v1/me/words/{id}', { params: { path: { id } }, body: { known } }));
}

export async function deleteWord(id: string, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/me/words/{id}', { params: { path: { id } } }));
}

export const wordsExportUrl = (format: 'csv' | 'anki'): string =>
	`/api/v1/me/words/export?format=${format}`;
