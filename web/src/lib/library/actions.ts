// What the Library does with a selection (ADR 0028): select all that matches, turn series into
// their works, hide and show many. Without state of its own, so that it can be tested.
import { listSeriesIds, listSeriesWorkIds } from '../api/comics';
import { api, type Api } from '../api/client';
import { addCollectionWorks, hideWorks, unhideWorks } from '../api/organise';
import { listWorkIds, type WorkQuery } from '../api/works';
import { inChunks, type ChunkResult } from './bulk';
import type { Selection } from './selection.svelte';

export type SelectView = 'books' | 'series';
export type SelectQuery = Pick<WorkQuery, 'q' | 'filter' | 'sort' | 'includeHidden'>;

/**
 * Add everything that matches to the selection. `stale`: the search changed while the answer was
 * on its way, so it was dropped. `limit`: not all of it fitted.
 */
export async function selectAll(
	selection: Selection,
	view: SelectView,
	query: SelectQuery,
	current: () => boolean,
	client: Api = api
): Promise<'ok' | 'limit' | 'stale'> {
	const list = view === 'books' ? listWorkIds : listSeriesIds;
	const asked = selection.epoch;
	const page = await list(query, client);
	// Also dropped when the selection was ended or cleared meanwhile.
	if (!current() || asked !== selection.epoch) return 'stale';
	selection.started = true;
	const fitted = selection.add(page.ids);
	return fitted && page.total <= page.ids.length ? 'ok' : 'limit';
}

/** The works the selected ids stand for: themselves, or every work of the selected series. */
export async function worksOf(
	view: SelectView,
	ids: readonly number[],
	includeHidden: boolean,
	client: Api = api
): Promise<number[]> {
	if (view === 'books') return [...ids];
	const found = await inChunks(ids, (chunk) => listSeriesWorkIds(chunk, includeHidden, client));
	if (found.error !== undefined) throw found.error;
	return found.results.flat();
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
