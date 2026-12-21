// The libraries as any signed-in user may see them (no folders), and which of them I chose not to
// see.
import { api, call, type Api } from './client';
import type { components } from './schema';

export type LibrarySummary = components['schemas']['LibrarySummary'];

export const listLibrarySummaries = (client: Api = api): Promise<LibrarySummary[]> =>
	call(client.GET('/api/v1/libraries/summary'));

/** The ids of the libraries I left out of my view. */
export const getHiddenLibraries = async (client: Api = api): Promise<number[]> =>
	(await call(client.GET('/api/v1/me/libraries'))).hidden_library_ids;

/** Replace that choice; answers with what the server has now. */
export const setHiddenLibraries = async (ids: number[], client: Api = api): Promise<number[]> =>
	(await call(client.PUT('/api/v1/me/libraries', { body: { hidden_library_ids: ids } })))
		.hidden_library_ids;
