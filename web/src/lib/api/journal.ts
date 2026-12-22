// The Journal and Clippings (ADR 0023): the timeline, the stats strip, "I read this before", the
// reading goal and the clippings. Types are aliases of the generated schema.
import { tzOffsetMinutes } from '../dates';
import { api, call, type Api } from './client';
import type { components } from './schema';

type Schemas = components['schemas'];

export type JournalPage = Schemas['JournalPage'];
export type JournalEntry = Schemas['JournalEntry'];
export type UnreadReview = Schemas['UnreadReview'];
export type JournalSummary = Schemas['JournalSummary'];
export type JournalWork = Schemas['ReadWork'];
export type ClippedBook = Schemas['ClippedBook'];
export type ClippingPreview = Schemas['ClippingPreview'];
export type ClippingOrder = Schemas['ClippingOrder'];
export type PastReadRequest = Schemas['PastReadRequest'];
export type PastReadResponse = Schemas['PastReadResponse'];
export type ClippingInfo = Schemas['ClippingInfo'];
export type ClippingEntry = Schemas['ClippingEntry'];
export type ClippingPage = Schemas['ClippingPage'];
export type ClippingKind = Schemas['ClippingKind'];
export type ClippingRect = Schemas['ClippingRect'];
export type CreateClipping = Schemas['CreateClippingRequest'];
export type UpdateClipping = Schemas['UpdateClippingRequest'];

export interface JournalQuery {
	year?: number;
	status?: 'finished' | 'abandoned';
	hasReview?: boolean;
	q?: string;
	limit?: number;
	offset?: number;
	/** A read to land on: the answer is the page that has it. */
	read?: number;
}

export function getJournal(query: JournalQuery = {}, client: Api = api): Promise<JournalPage> {
	return call(
		client.GET('/api/v1/me/journal', {
			params: {
				query: {
					year: query.year,
					status: query.status,
					has_review: query.hasReview || undefined,
					q: query.q || undefined,
					limit: query.limit,
					offset: query.offset,
					read: query.read,
					include_clipped: true
				}
			}
		})
	);
}

export function getJournalSummary(year: number, client: Api = api): Promise<JournalSummary> {
	const tz_offset_minutes = tzOffsetMinutes(new Date(year, 0, 1));
	return call(
		client.GET('/api/v1/me/journal/summary', { params: { query: { year, tz_offset_minutes } } })
	);
}

export async function putReadingGoal(
	year: number,
	books: number | null,
	client: Api = api
): Promise<void> {
	await call(
		client.PUT('/api/v1/me/reading-goals/{year}', {
			params: { path: { year } },
			body: { books }
		})
	);
}

/** "I read this before": a finished read (a month, or an unknown date) with the review. */
export function createPastReadReview(
	workId: number,
	body: PastReadRequest,
	client: Api = api
): Promise<PastReadResponse> {
	return call(
		client.POST('/api/v1/works/{id}/journal-review', {
			params: { path: { id: workId } },
			body
		})
	);
}

export function journalExportUrl(year?: number | null): string {
	return `/api/v1/me/journal/export.md${year ? `?year=${year}` : ''}`;
}

export interface ClippingQuery {
	kind?: ClippingKind;
	workId?: number;
	q?: string;
	limit?: number;
	offset?: number;
}

export function listClippings(query: ClippingQuery = {}, client: Api = api): Promise<ClippingPage> {
	return call(
		client.GET('/api/v1/me/clippings', {
			params: {
				query: {
					kind: query.kind,
					work_id: query.workId,
					q: query.q || undefined,
					limit: query.limit,
					offset: query.offset
				}
			}
		})
	);
}

export function listWorkClippings(
	workId: number,
	query: {
		limit?: number;
		offset?: number;
		sort?: ClippingOrder;
		kind?: ClippingKind;
		q?: string;
	} = {},
	client: Api = api
): Promise<ClippingPage> {
	return call(
		client.GET('/api/v1/works/{id}/clippings', { params: { path: { id: workId }, query } })
	);
}

/** The clippings of every volume of a series: volumes in reading order, each in book order. */
export function listSeriesClippings(
	seriesId: number,
	query: { limit?: number; offset?: number; kind?: ClippingKind; q?: string } = {},
	client: Api = api
): Promise<ClippingPage> {
	return call(
		client.GET('/api/v1/series/{id}/clippings', { params: { path: { id: seriesId }, query } })
	);
}

export function getClipping(id: string, client: Api = api): Promise<ClippingEntry> {
	return call(client.GET('/api/v1/clippings/{id}', { params: { path: { id } } }));
}

export function createClipping(
	itemId: number,
	body: CreateClipping,
	client: Api = api
): Promise<ClippingInfo> {
	return call(
		client.POST('/api/v1/items/{id}/clippings', { params: { path: { id: itemId } }, body })
	);
}

export function updateClipping(
	id: string,
	body: UpdateClipping,
	client: Api = api
): Promise<ClippingInfo> {
	return call(client.PATCH('/api/v1/clippings/{id}', { params: { path: { id } }, body }));
}

export async function deleteClipping(id: string, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/clippings/{id}', { params: { path: { id } } }));
}
