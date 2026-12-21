// Run a search to the end, or until it is cancelled or the list is full. Pure.
import { MAX_RESULTS, type SearchHit, type SearchUpdate } from './results';

export interface SearchProgress {
	hits: SearchHit[];
	/** 0 to 1. */
	progress: number;
	/** The list was cut at the limit. */
	full: boolean;
}

export async function runSearch(
	source: AsyncIterable<SearchUpdate>,
	signal: AbortSignal,
	onUpdate: (state: SearchProgress) => void,
	limit = MAX_RESULTS
): Promise<void> {
	let hits: SearchHit[] = [];
	let progress = 0;
	// Leaving the loop early ends the generator, which stops the search.
	for await (const update of source) {
		if (signal.aborted) return;
		if (update.hits) hits = [...hits, ...update.hits].slice(0, limit);
		if (update.progress !== undefined) progress = update.progress;
		const full = hits.length >= limit;
		onUpdate({ hits, progress, full });
		if (full) return;
	}
	if (!signal.aborted) onUpdate({ hits, progress: 1, full: false });
}
