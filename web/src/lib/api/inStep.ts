// The map of a book's ebook and audiobook (ADR 0040).
import { api, call, ApiError, type Api } from './client';
import type { components } from './schema';
import type { ServerInfo } from './info';

export type InStep = components['schemas']['InStep'];

export function inStepSupported(info: ServerInfo | null | undefined): boolean {
	return info?.features?.in_step === true;
}

/** The map of a work, of the pair with `itemId` when given. Null when there is none. */
export async function getInStep(
	workId: number,
	itemId?: number,
	client: Api = api
): Promise<InStep | null> {
	try {
		// Most books have no map: the answer is then empty (204).
		const map = await call(
			client.GET('/api/v1/works/{id}/in-step', {
				params: { path: { id: workId }, query: { item: itemId } }
			})
		);
		return map ?? null;
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) return null;
		throw e;
	}
}
