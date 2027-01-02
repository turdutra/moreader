// Level 2 of ADR 0040: the sentences of a book with their times, and for the admin the voice models
// and the alignment of a work.
import { api, call, type Api } from './client';
import type { ServerInfo } from './info';
import type { components } from './schema';

export type Sentences = components['schemas']['InStepSentences'];
export type VoiceModel = components['schemas']['VoiceModel'];
export type Alignment = components['schemas']['AlignmentStatus'];

export const followsVoice = (info: ServerInfo | null | undefined): boolean =>
	info?.features?.follow_voice === true;

/** Null when there is no level 2 map (the answer is then empty, 204). */
export const getSentences = async (
	workId: number,
	itemId: number,
	chapter: number,
	client: Api = api
): Promise<Sentences | null> =>
	(await call(
		client.GET('/api/v1/works/{id}/in-step/sentences', {
			params: { path: { id: workId }, query: { item: itemId, chapter } }
		})
	)) ?? null;

export const listVoiceModels = (client: Api = api): Promise<VoiceModel[]> =>
	call(client.GET('/api/v1/voice-models'));

export const installVoiceModel = async (language: string, client: Api = api): Promise<void> => {
	await call(client.POST('/api/v1/voice-models/{language}', { params: { path: { language } } }));
};

export const removeVoiceModel = async (language: string, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/voice-models/{language}', { params: { path: { language } } }));
};

const work = (id: number) => ({ params: { path: { id } } });

export const getAlignment = (workId: number, client: Api = api): Promise<Alignment> =>
	call(client.GET('/api/v1/works/{id}/alignment', work(workId)));

export const startAlignment = async (workId: number, client: Api = api): Promise<void> => {
	await call(client.POST('/api/v1/works/{id}/alignment', work(workId)));
};

export const acceptAlignment = async (workId: number, client: Api = api): Promise<void> => {
	await call(client.POST('/api/v1/works/{id}/alignment/accept', work(workId)));
};

export const removeAlignment = async (workId: number, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/works/{id}/alignment', work(workId)));
};
