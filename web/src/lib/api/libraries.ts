// The libraries as any signed-in user may see them (no folders): for the library filter.
import { api, call, type Api } from './client';
import type { components } from './schema';

export type LibrarySummary = components['schemas']['LibrarySummary'];

export const listLibrarySummaries = (client: Api = api): Promise<LibrarySummary[]> =>
	call(client.GET('/api/v1/libraries/summary'));
