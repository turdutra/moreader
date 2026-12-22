// Comics, manga and series (ADR 0012): the types come from the generated schema; the names below
// are kept so the pages that import them did not change when the server side was merged.
import { api, call, type Api } from './client';
import type { components } from './schema';
import type { WorkDetail, IdList, ItemInfo, ItemKind, Source, WorkSummary } from './works';
import { createRead, listMyReadsOfWork, updateRead } from './reviews';
import { todayLocal } from '../dates';

type Schemas = components['schemas'];

/** Every item kind, comics, MOBI and FB2 included. */
export type AnyItemKind = ItemKind;
export type ReadingDirection = Schemas['ReadingDirection'];

/** The comic fields of `WorkDetail` (volume, chapter, direction, rating, genres, tags). */
export type ComicWorkFields = Pick<
	WorkDetail,
	'volume_number' | 'chapter_number' | 'reading_direction' | 'age_rating' | 'genres' | 'tags'
>;
export type ComicWorkDetail = WorkDetail;
export type ComicWorkSummary = WorkSummary;
export type ComicItemInfo = ItemInfo;

export type ComicPage = Schemas['PageInfo'];
export type PagesResponse = Schemas['PagesResponse'];

/** The image bytes of one page; `width` (px) asks for a resized copy, at most that wide. */
export function pageUrl(itemId: number, index: number, width?: number): string {
	const query = width ? `?width=${encodeURIComponent(String(width))}` : '';
	return `/api/v1/items/${itemId}/pages/${index}${query}`;
}

/** The pages of a comic item, in reading order (`index` is what the page URL takes). */
export async function getPages(itemId: number, client: Api = api): Promise<ComicPage[]> {
	const body = await call(
		client.GET('/api/v1/items/{id}/pages', { params: { path: { id: itemId } } })
	);
	return body.pages;
}

// --- series ---

export type SeriesSummary = Schemas['SeriesSummary'];
export type SeriesPage = Schemas['SeriesPage'];
/** One work in a series, in the order the server sent (volume, chapter, title; specials last). */
export type SeriesWork = Schemas['SeriesWork'];
export type SeriesDetail = Schemas['SeriesDetail'] & {
	description?: string | null;
	published_year?: number | null;
	source?: Source | null;
};

export interface SeriesQuery {
	q?: string;
	libraryId?: number;
	/** As the works list: only series with a matching book are listed and counted (JSON text). */
	filter?: string;
	/** `name`, `added` or `last_read`, `-` in front reverses. */
	sort?: string;
	/** Also count the works I hid. */
	includeHidden?: boolean;
	limit?: number;
	offset?: number;
	signal?: AbortSignal;
}

export function listSeries(query: SeriesQuery = {}, client: Api = api): Promise<SeriesPage> {
	return call(
		client.GET('/api/v1/series', {
			params: {
				query: {
					limit: query.limit,
					offset: query.offset,
					q: query.q || undefined,
					library_id: query.libraryId,
					filter: query.filter,
					include_hidden: query.includeHidden ? true : undefined,
					sort: query.sort
				}
			},
			signal: query.signal
		})
	);
}

/** The ids of every series `listSeries` would list, in its order (at most 10,000). */
export function listSeriesIds(
	query: Pick<SeriesQuery, 'q' | 'filter' | 'sort' | 'includeHidden'>,
	client: Api = api
): Promise<IdList> {
	const params = {
		q: query.q || undefined,
		filter: query.filter,
		sort: query.sort,
		include_hidden: query.includeHidden ? true : undefined
	};
	return call(client.GET('/api/v1/series/ids', { params: { query: params } }));
}

/** The works of these series (at most 500), series by series in reading order. */
export async function listSeriesWorkIds(
	seriesIds: number[],
	includeHidden: boolean,
	client: Api = api
): Promise<number[]> {
	const done = await call(
		client.POST('/api/v1/series/works', {
			body: { series_ids: seriesIds, include_hidden: includeHidden }
		})
	);
	return done.ids;
}

export function getSeries(id: number, client: Api = api): Promise<SeriesDetail> {
	return call(client.GET('/api/v1/series/{id}', { params: { path: { id } } }));
}

/** The work whose cover to show for a series (its `cover_work_id`, or the one in `cover_url`). */
export function seriesCoverWorkId(series: SeriesSummary): number | null {
	if (typeof series.cover_work_id === 'number') return series.cover_work_id;
	const match = /\/works\/(\d+)\/cover/.exec(series.cover_url ?? '');
	return match ? Number(match[1]) : null;
}

// --- editing the reading direction ---

/** Set the reading direction of a work (admin): `reading_direction` on `PATCH /api/v1/works/{id}`. */
export async function setReadingDirection(
	workId: number,
	direction: ReadingDirection,
	client: Api = api
): Promise<ComicWorkDetail> {
	return call(
		client.PATCH('/api/v1/works/{id}', {
			params: { path: { id: workId } },
			body: { reading_direction: direction }
		})
	);
}

/**
 * Mark a work finished (the series page's "Mark finished"): finishes the read in progress, or adds
 * a finished one. Same rule as the review panel on the work page.
 */
export async function markWorkFinished(workId: number): Promise<void> {
	const reads = await listMyReadsOfWork(workId);
	const open = reads.find((r) => r.status === 'want' || r.status === 'reading');
	const today = todayLocal();
	if (open) await updateRead(open.id, { status: 'finished', finished_on: today });
	else await createRead(workId, { status: 'finished', finished_on: today });
}
