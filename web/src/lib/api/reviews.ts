// Ratings, reviews, reads, history, statistics and the changes feed of the signed-in user.
import { tzOffsetMinutes } from '../dates';
import { api, call, type Api } from './client';
import type { components } from './schema';

export type ReviewInfo = components['schemas']['ReviewInfo'];
export type PublicReviewInfo = components['schemas']['PublicReviewInfo'];
export type ReadInfo = components['schemas']['ReadInfo'];
export type ReadStatus = components['schemas']['ReadStatus'];
export type ReadFormat = components['schemas']['ReadFormat'];
export type ReadEntry = components['schemas']['ReadEntry'];
export type ReadPage = components['schemas']['ReadPage'];
export type StatsInfo = components['schemas']['StatsInfo'];
export type ScopeInfo = components['schemas']['ScopeInfo'];
export type CreateReadRequest = components['schemas']['CreateReadRequest'];
export type UpdateReadRequest = components['schemas']['UpdateReadRequest'];

/** Your review of a work, or `null` if you have none. */
export async function getMyReview(workId: number, client: Api = api): Promise<ReviewInfo | null> {
	const review = await call(
		client.GET('/api/v1/works/{id}/review', { params: { path: { id: workId } } })
	);
	return review ?? null;
}

/** Write (replace) your review. */
export function putMyReview(
	workId: number,
	body: { rating_half_stars: number | null; body: string; private: boolean },
	client: Api = api
): Promise<ReviewInfo> {
	return call(client.PUT('/api/v1/works/{id}/review', { params: { path: { id: workId } }, body }));
}

export async function deleteMyReview(workId: number, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/works/{id}/review', { params: { path: { id: workId } } }));
}

/** The other users' public reviews of a work. */
export function listPublicReviews(workId: number, client: Api = api): Promise<PublicReviewInfo[]> {
	return call(client.GET('/api/v1/works/{id}/reviews', { params: { path: { id: workId } } }));
}

export function listMyReadsOfWork(workId: number, client: Api = api): Promise<ReadInfo[]> {
	return call(client.GET('/api/v1/works/{id}/reads', { params: { path: { id: workId } } }));
}

export function createRead(
	workId: number,
	body: CreateReadRequest,
	client: Api = api
): Promise<ReadInfo> {
	return call(client.POST('/api/v1/works/{id}/reads', { params: { path: { id: workId } }, body }));
}

export function updateRead(
	id: number,
	body: UpdateReadRequest,
	client: Api = api
): Promise<ReadInfo> {
	return call(client.PATCH('/api/v1/reads/{id}', { params: { path: { id } }, body }));
}

export async function deleteRead(id: number, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/reads/{id}', { params: { path: { id } } }));
}

export interface HistoryQuery {
	status?: ReadStatus;
	year?: number;
	limit?: number;
	offset?: number;
}

export function listHistory(query: HistoryQuery = {}, client: Api = api): Promise<ReadPage> {
	return call(client.GET('/api/v1/me/reads', { params: { query } }));
}

/**
 * Reading stats. The browser's time zone goes along so that the server counts hours listened from
 * local midnights: the offset in effect on 1 January of `year` (now, when no year is asked).
 */
export function getStats(year?: number, client: Api = api): Promise<StatsInfo> {
	const tz_offset_minutes = tzOffsetMinutes(year === undefined ? new Date() : new Date(year, 0, 1));
	return call(client.GET('/api/v1/me/stats', { params: { query: { year, tz_offset_minutes } } }));
}
