// The books and series of the Library in one list (ADR 0034).
import { api, call, type Api } from './client';
import type { components } from './schema';
import type { IdList, WorkQuery } from './works';

export type LibraryEntry = components['schemas']['LibraryEntry'];
export type LibraryPage = components['schemas']['LibraryPage'];

function params(query: Pick<WorkQuery, 'q' | 'filter' | 'sort' | 'includeHidden'>) {
	return {
		q: query.q || undefined,
		filter: query.filter || undefined,
		sort: query.sort || undefined,
		include_hidden: query.includeHidden ? true : undefined
	};
}

/** One page of cards: a book, or a series with two or more matching books. */
export function listLibrary(
	query: Pick<WorkQuery, 'q' | 'filter' | 'sort' | 'includeHidden' | 'limit' | 'offset'>,
	client: Api = api
): Promise<LibraryPage> {
	return call(
		client.GET('/api/v1/library', {
			params: { query: { ...params(query), limit: query.limit, offset: query.offset } }
		})
	);
}

/** The matching books in the order of the cards, a series' books together (at most 10,000). */
export function listLibraryIds(
	query: Pick<WorkQuery, 'q' | 'filter' | 'sort' | 'includeHidden'>,
	client: Api = api
): Promise<IdList> {
	return call(client.GET('/api/v1/library/ids', { params: { query: params(query) } }));
}
