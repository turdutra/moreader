// The voices of the server's speech server (ADR 0039, slice 10).
import { api, ApiError, call, type Api } from './client';
import type { ServerInfo } from './info';
import type { components } from './schema';

export type ServerVoiceInfo = components['schemas']['SpeechVoice'];

/** Is a speech server set up (`MOREADER_TTS_URL`)? */
export function speechEnabled(info: ServerInfo | null | undefined): boolean {
	return info?.features?.speech === true;
}

export function speechVoices(client: Api = api): Promise<ServerVoiceInfo[]> {
	return call(client.GET('/api/v1/speech/voices'));
}

/** The longest wait the server may ask for that is still shorter than giving up on it. */
const MAX_BUSY_WAIT_S = 10;

/** One sentence as audio. When the server says "later", the answer waits that long. */
export async function speechClip(
	text: string,
	voice: string,
	language: string,
	signal: AbortSignal,
	client: Api = api
): Promise<Blob> {
	try {
		return (await call(
			client.POST('/api/v1/speech', {
				body: { text, voice, language },
				parseAs: 'blob',
				signal
			})
		)) as unknown as Blob;
	} catch (e) {
		if (e instanceof ApiError && e.retryAfter !== null) {
			const wait = Math.min(e.retryAfter, MAX_BUSY_WAIT_S) * 1000;
			await new Promise((resolve) => setTimeout(resolve, wait));
		}
		throw e;
	}
}
