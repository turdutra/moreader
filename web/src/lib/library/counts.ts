// The books the filters match inside one series or folder (their pages). The counts of the series
// cards and the Folders view come from the server.
import type { CollectionInfo } from '../api/organise';
import { listWorks, type WorkSummary } from '../api/works';
import { api, type Api } from '../api/client';
import { filtersJson, type LibraryFilters } from './filters';

const PAGE = 200;
/** The most books read to count (a home library is far below this). */
const CAP = 20_000;

/** Every book a filter matches. */
export async function matchingWorks(
	query: {
		filter: unknown;
		libraryId?: number | null;
		/** Also the works I hid. */
		includeHidden?: boolean;
		signal?: AbortSignal;
	},
	client: Api = api
): Promise<WorkSummary[]> {
	const found: WorkSummary[] = [];
	for (let offset = 0; offset < CAP; offset += PAGE) {
		query.signal?.throwIfAborted();
		const page = await listWorks(
			{
				filter: query.filter === null ? undefined : JSON.stringify(query.filter),
				libraryId: query.libraryId ?? undefined,
				includeHidden: query.includeHidden,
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

/**
 * The filter of the books inside a folder that the filters match: a smart folder is its own rules,
 * any other folder is `in_collection`.
 */
export function folderFilter(
	folder: Pick<CollectionInfo, 'id' | 'kind' | 'filter'>,
	filters: LibraryFilters
): unknown {
	const own =
		folder.kind === 'smart' ? (folder.filter ?? { all: [] }) : { in_collection: folder.id };
	return filtersJson(filters, [own]);
}
