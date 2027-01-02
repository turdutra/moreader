// Comics, manga and series (ADR 0012): the types come from the generated schema; the names below
// are kept so the pages that import them did not change when the server side was merged.
import { api, call, type Api } from './client';
import type { components } from './schema';
import type { WorkDetail, ItemInfo, ItemKind, WorkSummary } from './works';
import { createRead, listMyReadsOfWork, updateRead } from './reviews';
import { todayLocal } from '../dates';

type Schemas = components['schemas'];

/** Every item kind, comics, MOBI and FB2 included. */
export type AnyItemKind = ItemKind;
export type ReadingDirection = Schemas['ReadingDirection'];

/** The comic fields of `WorkDetail` (volume, chapter, direction, rating, genres, tags). */
export type ComicWorkFields = Pick<
	WorkDetail,
	| 'volume_number'
	| 'chapter_number'
	| 'volume_end'
	| 'chapter_end'
	| 'reading_direction'
	| 'age_rating'
	| 'genres'
	| 'tags'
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

// --- repeated pages (ADR 0039 slice 13) ---

export type RepeatedGroup = Schemas['RepeatedGroup'];
export type PageChange = Schemas['PageChange'];

export async function getRepeatedPages(
	seriesId: number,
	client: Api = api
): Promise<RepeatedGroup[]> {
	const body = await call(
		client.GET('/api/v1/series/{id}/repeated-pages', { params: { path: { id: seriesId } } })
	);
	return body.groups;
}

/** Hide a page in every comic of the series that has the same picture; `dryRun` only says how many. */
export function hidePage(
	itemId: number,
	index: number,
	dryRun = false,
	client: Api = api
): Promise<PageChange> {
	return call(
		client.POST('/api/v1/items/{id}/pages/{index}/hide', {
			params: { path: { id: itemId, index }, query: { dry_run: dryRun } }
		})
	);
}

export function showPage(itemId: number, index: number, client: Api = api): Promise<PageChange> {
	return call(
		client.POST('/api/v1/items/{id}/pages/{index}/show', {
			params: { path: { id: itemId, index } }
		})
	);
}

// --- series ---

export type SeriesSummary = Schemas['SeriesSummary'];
/** One work in a series, in the order the server sent (volume, chapter, title; specials last). */
export type SeriesWork = Schemas['SeriesWork'];
export type SeriesDetail = Schemas['SeriesDetail'];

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
