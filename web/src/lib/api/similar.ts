// Similar books and recommendations (ADR 0027).
import { api, call, type Api } from './client';
import type { components } from './schema';

// TEMPORARY until the server's types are in schema.d.ts.
type WorkSummary = components['schemas']['WorkSummary'];
export interface ExternalBook {
	id: number;
	title: string;
	authors: string[];
	published_year?: number | null;
	cover_url?: string | null;
	url: string;
	/** Plain text. */
	description?: string | null;
}
export interface SimilarBook {
	work?: WorkSummary | null;
	external?: ExternalBook | null;
	because: { work_id: number; title: string }[];
}
export interface Recommendations {
	status: 'ready' | 'pending';
	items: SimilarBook[];
}
export interface SimilarBooks extends Recommendations {
	source: 'hardcover' | 'library';
}

export function getSimilarBooks(workId: number, client: Api = api): Promise<SimilarBooks> {
	return call(
		client.GET('/api/v1/works/{id}/similar' as never, { params: { path: { id: workId } } } as never)
	);
}

export function getRecommendations(client: Api = api): Promise<Recommendations> {
	return call(client.GET('/api/v1/me/recommendations' as never));
}
