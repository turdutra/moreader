// What the Library does with a selection (ADR 0028): select all that matches, hide and show many.
// Without state of its own, so that it can be tested.
import { api, type Api } from '../api/client';
import { listLibraryIds } from '../api/library';
import { addCollectionWorks, hideWorks, unhideWorks } from '../api/organise';
import type { WorkQuery } from '../api/works';
import { inChunks, type ChunkResult } from './bulk';
import type { Selection } from './selection.svelte';

export type SelectQuery = Pick<WorkQuery, 'q' | 'filter' | 'sort' | 'includeHidden'>;

/**
 * Add every book that matches to the selection. `stale`: the search changed while the answer was
 * on its way, so it was dropped. `limit`: not all of it fitted.
 */
export async function selectAll(
	selection: Selection,
	query: SelectQuery,
	current: () => boolean,
	client: Api = api
): Promise<'ok' | 'limit' | 'stale'> {
	const asked = selection.epoch;
	const page = await listLibraryIds(query, client);
	// Also dropped when the selection was ended or cleared meanwhile.
	if (!current() || asked !== selection.epoch) return 'stale';
	selection.started = true;
	const fitted = selection.add(page.ids);
	return fitted && page.total <= page.ids.length ? 'ok' : 'limit';
}

/** Hide them; `results` are the newly hidden ones of each chunk. */
export function hideMany(
	ids: readonly number[],
	client: Api = api
): Promise<ChunkResult<number[]>> {
	return inChunks(ids, (chunk) => hideWorks(chunk, client));
}

/** Show them again; `results` are the counts of each chunk. */
export function unhideMany(
	ids: readonly number[],
	client: Api = api
): Promise<ChunkResult<number>> {
	return inChunks(ids, (chunk) => unhideWorks(chunk, client));
}

/** Put them in a folder; `results` are the counts of newly added of each chunk. */
export function addMany(
	folderId: number,
	ids: readonly number[],
	client: Api = api
): Promise<ChunkResult<number>> {
	return inChunks(ids, (chunk) => addCollectionWorks(folderId, chunk, client));
}

export const sum = (counts: readonly number[]) => counts.reduce((a, b) => a + b, 0);
