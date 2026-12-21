// Counting the books the chips match, per series and per folder.
import type { CollectionInfo } from '../api/organise';
import { listWorks, type WorkSummary } from '../api/works';
import { api, type Api } from '../api/client';
import { chipFilter } from './view';

const PAGE = 200;
/** The most books read to count (a home library is far below this). */
const CAP = 20_000;

/** Every book a filter matches. */
export async function matchingWorks(
	query: { filter: unknown; libraryId?: number | null; signal?: AbortSignal },
	client: Api = api
): Promise<WorkSummary[]> {
	const found: WorkSummary[] = [];
	for (let offset = 0; offset < CAP; offset += PAGE) {
		query.signal?.throwIfAborted();
		const page = await listWorks(
			{
				filter: query.filter === null ? undefined : JSON.stringify(query.filter),
				libraryId: query.libraryId ?? undefined,
				limit: PAGE,
				offset,
				signal: query.signal
			},
			client
		);
		found.push(...page.items);
		if (page.items.length === 0 || found.length >= page.total) break;
	}
	return found;
}

/** How many of the books are in each series. */
export function countBySeries(works: readonly WorkSummary[]): Map<number, number> {
	const counts = new Map<number, number>();
	for (const work of works) {
		if (!work.series) continue;
		counts.set(work.series.id, (counts.get(work.series.id) ?? 0) + 1);
	}
	return counts;
}

/**
 * The filter of the books inside a folder that the chips match: a smart folder is its own rules,
 * any other folder is `in_collection`.
 */
export function folderFilter(
	folder: Pick<CollectionInfo, 'id' | 'kind' | 'filter'>,
	chips: { kind: string | null; filter?: string | null }
): unknown {
	const own =
		folder.kind === 'smart' ? (folder.filter ?? { all: [] }) : { in_collection: folder.id };
	return chipFilter(chips, [own]);
}

/** Run `task` over `items`, at most `width` at a time. */
export async function pooled<T>(
	items: readonly T[],
	width: number,
	task: (item: T) => Promise<void>
): Promise<void> {
	let next = 0;
	const worker = async () => {
		while (next < items.length) await task(items[next++]);
	};
	await Promise.all(Array.from({ length: Math.min(width, items.length) }, worker));
}
