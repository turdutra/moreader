// Level 2 of ADR 0040: the sentences of a book with their times, and for the admin the voice models
// and the alignment of a work. The types are written from the contract until `openapi.json` has
// these routes; then they come from `schema.d.ts`.
import { t } from '../i18n/index.svelte';
import { ApiError, CSRF_HEADERS, toApiError } from './client';
import type { ServerInfo } from './info';
import type { TimedSentence } from '../follow/follower';

export const followsVoice = (info: ServerInfo | null | undefined): boolean =>
	(info?.features as { follow_voice?: boolean } | undefined)?.follow_voice === true;

export interface Sentences {
	ebook_item_id: number;
	audio_item_id: number;
	made_at: number;
	chapters: { chapter: number; href: string; length: number; sentences: TimedSentence[] }[];
}

export interface VoiceModel {
	language: string;
	name: string;
	licence: string;
	licence_url: string;
	source_url: string;
	/** Bytes. */
	size: number;
	installed: boolean;
	installing: boolean;
	/** 0 to 1. */
	progress: number | null;
	error: string | null;
}

export type AlignmentState = 'none' | 'queued' | 'running' | 'done' | 'doubtful' | 'failed';

export interface Alignment {
	state: AlignmentState;
	progress: number | null;
	/** The share of the sentences found in the audio, 0 to 1. */
	matched: number | null;
	language: string | null;
	model_installed: boolean;
	/** False: nothing can be done for this book. */
	possible: boolean;
	reason: string | null;
	error: string | null;
	made_at: number | null;
}

/** The answer's JSON, or null for an empty one. Throws `ApiError`. */
async function request<T>(method: string, path: string, fetcher: typeof fetch): Promise<T | null> {
	let response: Response;
	try {
		response = await fetcher(path, {
			method,
			credentials: 'include',
			headers: { ...CSRF_HEADERS }
		});
	} catch {
		throw new ApiError(0, 'network', t('common.error.cannotReach'));
	}
	if (!response.ok) throw toApiError(response, await response.json().catch(() => null));
	if (response.status === 202 || response.status === 204) return null;
	return (await response.json()) as T;
}

const defaultFetch: typeof fetch = (...args) => fetch(...args);

/** Null when there is no level 2 map. */
export const getSentences = (
	workId: number,
	itemId: number,
	chapter: number,
	fetcher = defaultFetch
): Promise<Sentences | null> =>
	request(
		'GET',
		`/api/v1/works/${workId}/in-step/sentences?item=${itemId}&chapter=${chapter}`,
		fetcher
	);

export const listVoiceModels = async (fetcher = defaultFetch): Promise<VoiceModel[]> =>
	(await request<VoiceModel[]>('GET', '/api/v1/voice-models', fetcher)) ?? [];

const model = (language: string) => `/api/v1/voice-models/${encodeURIComponent(language)}`;

export const installVoiceModel = (language: string, fetcher = defaultFetch) =>
	request('POST', model(language), fetcher);

export const removeVoiceModel = (language: string, fetcher = defaultFetch) =>
	request('DELETE', model(language), fetcher);

const alignment = (workId: number) => `/api/v1/works/${workId}/alignment`;

export const getAlignment = (workId: number, fetcher = defaultFetch) =>
	request<Alignment>('GET', alignment(workId), fetcher);

export const startAlignment = (workId: number, fetcher = defaultFetch) =>
	request('POST', alignment(workId), fetcher);

export const acceptAlignment = (workId: number, fetcher = defaultFetch) =>
	request('POST', `${alignment(workId)}/accept`, fetcher);

export const removeAlignment = (workId: number, fetcher = defaultFetch) =>
	request('DELETE', alignment(workId), fetcher);
