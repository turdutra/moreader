// Comics, manga and series (ADR 0012).
//
// The server side of ADR 0012 is built in parallel, so these endpoints and fields are not in
// openapi.json / schema.d.ts yet. Every type below is written by hand to match the contract of the
// ADR, and the whole web client reaches the new API only through this module. After the server
// merge (`just openapi`) switch each `TODO(openapi)` spot to the generated types: this is the one
// file to change. Everything is read defensively: a field the server does not send behaves as it
// did before ADR 0012.
import { ApiError, api, call, getJson, type Api } from './client';
import { buildQuery } from '../url';
import type { WorkDetail, ItemInfo, ItemKind, WorkSummary } from './works';
import { createRead, listMyReadsOfWork, updateRead, type ReadStatus } from './reviews';
import { todayLocal } from '../dates';

// TODO(openapi): switch to generated types after the server merge
/** The formats of ADR 0012. The generated `ItemKind` will contain all of them after the merge. */
export type AnyItemKind = ItemKind | 'comic' | 'mobi' | 'fb2';

// TODO(openapi): switch to generated types after the server merge
export type ReadingDirection = 'ltr' | 'rtl' | 'webtoon';

// TODO(openapi): switch to generated types after the server merge
/** The new `WorkDetail` fields (all optional here: an older server does not send them). */
export interface ComicWorkFields {
	volume_number?: number | null;
	chapter_number?: number | null;
	reading_direction?: ReadingDirection | null;
	age_rating?: string | null;
	genres?: string[] | null;
	tags?: string[] | null;
}

/** `WorkDetail` as it will be after ADR 0012. */
export type ComicWorkDetail = WorkDetail & ComicWorkFields;
/** `WorkSummary` (the library grid) with the volume and chapter, if the server sends them. */
export type ComicWorkSummary = WorkSummary &
	Pick<ComicWorkFields, 'volume_number' | 'chapter_number'>;
/** `ItemInfo` with the new kinds. */
export type ComicItemInfo = Omit<ItemInfo, 'kind'> & { kind: AnyItemKind };

// TODO(openapi): switch to generated types after the server merge
export interface ComicPage {
	/** The index the page URL takes: use it as given, do not compute it. */
	index: number;
	name: string;
	/** Natural size; null when the server did not decode the image to find out. */
	width?: number | null;
	height?: number | null;
}

// TODO(openapi): switch to generated types after the server merge
export interface PagesResponse {
	count: number;
	pages: ComicPage[];
}

/** The image bytes of one page; `width` (px) asks for a resized copy, at most that wide. */
export function pageUrl(itemId: number, index: number, width?: number): string {
	return `/api/v1/items/${itemId}/pages/${index}${buildQuery({ width })}`;
}

// TODO(openapi): switch to generated types after the server merge (GET /api/v1/items/{id}/pages)
export async function getPages(itemId: number): Promise<ComicPage[]> {
	const body = await getJson<Partial<PagesResponse>>(`/api/v1/items/${itemId}/pages`);
	return Array.isArray(body.pages) ? body.pages : [];
}

// --- series ---

// TODO(openapi): switch to generated types after the server merge
export interface SeriesSummary {
	id: number;
	name: string;
	work_count: number;
	/** The work whose cover stands for the series. */
	cover_work_id?: number | null;
	cover_url?: string | null;
	library_id?: number | null;
	/** How many of its works I finished. */
	finished_count?: number | null;
}

export interface SeriesPage {
	items: SeriesSummary[];
	total: number;
	limit?: number;
	offset?: number;
}

/** One work in a series, in the order the server sent (volume, chapter, title; specials last). */
export interface SeriesWork {
	/** The work id. */
	id: number;
	title: string;
	volume_number?: number | null;
	chapter_number?: number | null;
	series_index?: number | null;
	cover_url?: string | null;
	kinds?: AnyItemKind[] | null;
	missing?: boolean | null;
	/** The item to open in the reader (the comic of the work), if the server says which. */
	item_id?: number | null;
	my_read_status?: ReadStatus | null;
	/** 0 to 100. */
	progress_percent?: number | null;
}

export interface SeriesDetail extends SeriesSummary {
	description?: string | null;
	authors?: { name: string }[] | null;
	genres?: string[] | null;
	tags?: string[] | null;
	age_rating?: string | null;
	reading_direction?: ReadingDirection | null;
	works: SeriesWork[];
}

export interface SeriesQuery {
	q?: string;
	libraryId?: number;
	limit?: number;
	offset?: number;
}

// TODO(openapi): switch to generated types after the server merge (GET /api/v1/series)
export async function listSeries(query: SeriesQuery = {}): Promise<SeriesPage> {
	const search = buildQuery({
		limit: query.limit,
		offset: query.offset,
		q: query.q || undefined,
		library_id: query.libraryId
	});
	const body = await getJson<Partial<SeriesPage> | SeriesSummary[]>(`/api/v1/series${search}`);
	if (Array.isArray(body)) return { items: body, total: body.length };
	return { ...body, items: body.items ?? [], total: body.total ?? body.items?.length ?? 0 };
}

// TODO(openapi): switch to generated types after the server merge (GET /api/v1/series/{id})
export async function getSeries(id: number): Promise<SeriesDetail> {
	const body = await getJson<Partial<SeriesDetail>>(`/api/v1/series/${id}`);
	return { ...(body as SeriesDetail), works: body.works ?? [] };
}

/** The work whose cover to show for a series (its `cover_work_id`, or the one in `cover_url`). */
export function seriesCoverWorkId(series: SeriesSummary): number | null {
	if (typeof series.cover_work_id === 'number') return series.cover_work_id;
	const match = /\/works\/(\d+)\/cover/.exec(series.cover_url ?? '');
	return match ? Number(match[1]) : null;
}

// --- editing the reading direction ---

/**
 * Set the reading direction of a work (admin). The server exposes it as `reading_direction` on
 * `PATCH /api/v1/works/{id}`. An older server answers 400 (unknown field): that becomes an
 * `ApiError` with a message the page can show.
 */
// TODO(openapi): switch to generated types after the server merge (`WorkEdit.reading_direction`)
export async function setReadingDirection(
	workId: number,
	direction: ReadingDirection,
	client: Api = api
): Promise<ComicWorkDetail> {
	try {
		return await call<ComicWorkDetail>(
			client.PATCH('/api/v1/works/{id}', {
				params: { path: { id: workId } },
				body: { reading_direction: direction } as never
			})
		);
	} catch (e) {
		if (e instanceof ApiError && (e.status === 400 || e.status === 422)) {
			throw new ApiError(
				e.status,
				e.code,
				'This server cannot change the reading direction yet.',
				e.retryAfter
			);
		}
		throw e;
	}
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
