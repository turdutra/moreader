// Similar books and recommendations (ADR 0027).
import { api, call, type Api } from './client';
import type { components } from './schema';

export type SimilarBooks = components['schemas']['SimilarBooks'];
export type Recommendations = components['schemas']['Recommendations'];
export type SimilarBook = components['schemas']['SimilarBook'];
export type ExternalBook = components['schemas']['ExternalBook'];

export function getSimilarBooks(workId: number, client: Api = api): Promise<SimilarBooks> {
	return call(client.GET('/api/v1/works/{id}/similar', { params: { path: { id: workId } } }));
}

/** Books like a whole series, without its own volumes. */
export function getSimilarToSeries(seriesId: number, client: Api = api): Promise<SimilarBooks> {
	return call(client.GET('/api/v1/series/{id}/similar', { params: { path: { id: seriesId } } }));
}

export function getRecommendations(client: Api = api): Promise<Recommendations> {
	return call(client.GET('/api/v1/me/recommendations'));
}
