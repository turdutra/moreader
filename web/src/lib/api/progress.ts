// Progress, listening sessions, the Continue row, chapters and single items.
import { t } from '../i18n/index.svelte';
import { ApiError, CSRF_HEADERS, api, call, sessionTaken, toApiError, type Api } from './client';
import type { components } from './schema';

export type ProgressInfo = components['schemas']['ProgressInfo'];
export type PutProgressRequest = components['schemas']['PutProgressRequest'];
export type ContinueEntry = components['schemas']['ContinueEntry'];
export type ContinueOther = components['schemas']['ContinueOther'];
export type ChapterInfo = components['schemas']['ChapterInfo'];
export type ItemDetail = components['schemas']['ItemDetail'];
export type ListeningRequest = components['schemas']['ListeningRequest'];

/** What `PUT .../progress` answered. A `stale` write was refused: `current` is the server's row. */
export type PutResult =
	{ kind: 'stored'; progress: ProgressInfo } | { kind: 'stale'; current: ProgressInfo };

export function getItem(itemId: number, client: Api = api): Promise<ItemDetail> {
	return call(client.GET('/api/v1/items/{id}', { params: { path: { id: itemId } } }));
}

/** The signed-in user's position in an item, or null if they have not started it. */
export function getProgress(itemId: number, client: Api = api): Promise<ProgressInfo | null> {
	return call(client.GET('/api/v1/items/{id}/progress', { params: { path: { id: itemId } } }));
}

/** Save a position. Resolves `stale` on 409 (the server has a newer one); other errors throw. */
export async function putProgress(
	itemId: number,
	body: PutProgressRequest,
	client: Api = api
): Promise<PutResult> {
	let result;
	try {
		result = await client.PUT('/api/v1/items/{id}/progress', {
			params: { path: { id: itemId } },
			body
		});
	} catch {
		throw new ApiError(0, 'network', t('common.error.cannotReach'));
	}
	if (result.response.status === 409) {
		const conflict = result.error as { current?: ProgressInfo } | undefined;
		if (conflict?.current) return { kind: 'stale', current: conflict.current };
	}
	if (!result.response.ok) throw toApiError(result.response, result.error);
	return { kind: 'stored', progress: result.data as ProgressInfo };
}

export function listContinue(limit?: number, client: Api = api): Promise<ContinueEntry[]> {
	return call(client.GET('/api/v1/continue', { params: { query: { limit } } }));
}

export function listChapters(itemId: number, client: Api = api): Promise<ChapterInfo[]> {
	return call(client.GET('/api/v1/items/{id}/chapters', { params: { path: { id: itemId } } }));
}

export function addListening(
	itemId: number,
	body: ListeningRequest,
	client: Api = api
): Promise<components['schemas']['ListeningInfo']> {
	return call(
		client.POST('/api/v1/items/{id}/listening', { params: { path: { id: itemId } }, body })
	);
}

/**
 * Send a request that must survive the page closing (`pagehide`): `fetch` with `keepalive`. It
 * cannot be awaited usefully, so errors are ignored (the next visit saves again).
 */
function sendKeepalive(method: 'PUT' | 'POST', path: string, body: unknown): void {
	if (sessionTaken()) return;
	try {
		void fetch(path, {
			method,
			keepalive: true,
			credentials: 'include',
			headers: { ...CSRF_HEADERS, 'Content-Type': 'application/json' },
			body: JSON.stringify(body)
		}).catch(() => undefined);
	} catch {
		// keepalive refused (body too large) or no fetch: nothing else to do while unloading
	}
}

export function putProgressKeepalive(itemId: number, body: PutProgressRequest): void {
	sendKeepalive('PUT', `/api/v1/items/${itemId}/progress`, body);
}

export function addListeningKeepalive(itemId: number, body: ListeningRequest): void {
	sendKeepalive('POST', `/api/v1/items/${itemId}/listening`, body);
}

export type ReadingRequest = components['schemas']['ReadingRequest'];

export function addReading(
	itemId: number,
	body: ReadingRequest,
	client: Api = api
): Promise<components['schemas']['ReadingInfo']> {
	return call(
		client.POST('/api/v1/items/{id}/reading', { params: { path: { id: itemId } }, body })
	);
}

export function addReadingKeepalive(itemId: number, body: ReadingRequest): void {
	sendKeepalive('POST', `/api/v1/items/${itemId}/reading`, body);
}
