// Similar books and recommendations (ADR 0027).
import { api, call, type Api } from './client';
import type { components } from './schema';

export type SimilarBooks = components['schemas']['SimilarBooks'];
export type Recommendations = components['schemas']['Recommendations'];
/** `provider` is `hardcover` or `anilist` (ADR 0029); `id` is unique only together with it. */
export type ExternalBook = components['schemas']['ExternalBook'] & { provider?: string };
export type SimilarBook = Omit<components['schemas']['SimilarBook'], 'external'> & {
	external?: ExternalBook | null;
};

export function getSimilarBooks(workId: number, client: Api = api): Promise<SimilarBooks> {
	return call(client.GET('/api/v1/works/{id}/similar', { params: { path: { id: workId } } }));
}

export function getRecommendations(client: Api = api): Promise<Recommendations> {
	return call(client.GET('/api/v1/me/recommendations'));
}
