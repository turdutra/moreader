// Works (books), their items and files, and the URLs of covers and file contents.
import { api, call, type Api } from './client';
import type { components } from './schema';
import { buildQuery } from '../url';

export type WorkSummary = components['schemas']['WorkSummary'];
/** Where the description came from (ADR 0029): "From AniList" links to `url`. */
export interface Source {
	provider: string;
	name: string;
	url: string;
}
export type WorkDetail = components['schemas']['WorkDetail'] & { source?: Source | null };
export type WorkPage = components['schemas']['WorkPage'];
export type ItemInfo = components['schemas']['ItemInfo'];
export type ItemKind = components['schemas']['ItemKind'];
export type FileInfo = components['schemas']['FileInfo'];
export type ContributorInfo = components['schemas']['ContributorInfo'];

export interface WorkQuery {
	q?: string;
	kind?: ItemKind;
	/** Only works that have an item in this library. */
	libraryId?: number;
	/** A filter as JSON text (`filter.ts`, ADR 0014). */
	filter?: string;
	/** `title`, `author`, `added`, `published`, `series`, `rating` or `last_read`, `-` reverses. */
	sort?: string;
	/** Also list the works I hid. */
	includeHidden?: boolean;
	limit?: number;
	offset?: number;
	signal?: AbortSignal;
}

export function listWorks(query: WorkQuery = {}, client: Api = api): Promise<WorkPage> {
	const params = {
		limit: query.limit,
		offset: query.offset,
		q: query.q || undefined,
		kind: query.kind,
		library_id: query.libraryId,
		filter: query.filter || undefined,
		sort: query.sort || undefined,
		include_hidden: query.includeHidden ? true : undefined
	};
	return call(client.GET('/api/v1/works', { params: { query: params }, signal: query.signal }));
}

export type IdList = components['schemas']['IdList'];

/** The ids of everything `listWorks` would list, in its order (at most 10,000). */
export function listWorkIds(
	query: Pick<WorkQuery, 'q' | 'filter' | 'sort' | 'includeHidden'>,
	client: Api = api
): Promise<IdList> {
	const params = {
		q: query.q || undefined,
		filter: query.filter || undefined,
		sort: query.sort || undefined,
		include_hidden: query.includeHidden ? true : undefined
	};
	return call(client.GET('/api/v1/works/ids', { params: { query: params } }));
}

export function getWork(id: number, client: Api = api): Promise<WorkDetail> {
	return call(client.GET('/api/v1/works/{id}', { params: { path: { id } } }));
}

export function listItemFiles(itemId: number, client: Api = api): Promise<FileInfo[]> {
	return call(client.GET('/api/v1/items/{id}/files', { params: { path: { id: itemId } } }));
}

/**
 * `<img src>` of a cover. `version` (e.g. the work's `updated_at`) makes the browser fetch the
 * image again after the cover was changed.
 */
export function coverUrl(
	workId: number,
	size: 'thumb' | 'full' = 'thumb',
	version?: number
): string {
	return `/api/v1/works/${workId}/cover${buildQuery({ size, v: version })}`;
}

/** URL of the bytes of a file; `download` asks for `Content-Disposition: attachment`. */
export function fileContentUrl(fileId: number, download = false): string {
	return `/api/v1/files/${fileId}/content${download ? buildQuery({ download: 1 }) : ''}`;
}

export type Facets = components['schemas']['Facets'];

/** The genres, formats and languages of the books a search and filter leave, with counts. */
export function getFacets(
	query: Pick<WorkQuery, 'q' | 'filter' | 'includeHidden' | 'signal'>,
	client: Api = api
): Promise<Facets> {
	const params = {
		q: query.q || undefined,
		filter: query.filter || undefined,
		include_hidden: query.includeHidden ? true : undefined
	};
	return call(client.GET('/api/v1/facets', { params: { query: params }, signal: query.signal }));
}
