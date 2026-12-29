// Where the page of a folder leads now that the Library is one list (ADR 0036). Pure.
import type { CollectionInfo } from '../api/organise';
import { emptyFilters, filtersFromJson } from './filters';
import { viewHref } from './view';

/** A shelf: the Library filtered by it (a reading list in its order). A smart folder: its filter. */
export function folderAddress(folder: CollectionInfo): string {
	if (folder.kind === 'smart')
		return viewHref({ q: '', sort: null }, filtersFromJson(folder.filter), true);
	return viewHref(
		{ q: '', sort: folder.ordered ? 'shelf' : null },
		{ ...emptyFilters(), shelves: [folder.id] }
	);
}
