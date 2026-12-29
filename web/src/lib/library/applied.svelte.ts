// The filters applied since the app was opened and the account's default (ADR 0023, amendment).
import { account, chooseLibraryFilter } from '../account.svelte';
import { safeStorage } from '../dictionary/language';
import { folders } from '../organise/folders.svelte';
import { session } from '../session.svelte';
import {
	effectiveFilters,
	fromStored,
	loadDefault,
	loadDefaultSort,
	nothingToKeep,
	parseFilters,
	toStored,
	type LibraryFilters
} from './filters';
import { knownShelves } from './shelves';

export const applied = $state({ filters: null as LibraryFilters | null });

export function defaultFilters(): LibraryFilters | null {
	const user = session.user?.id;
	if (user === undefined) return null;
	// The account's when the server said; else this browser's copy of it.
	return fromStored(
		account.settings ? account.settings.library_filter : loadDefault(safeStorage(), user)
	);
}

/** The filters in force at this address. */
export function currentFilters(search: {
	get(name: string): string | null;
	getAll(name: string): string[];
}): LibraryFilters {
	const found = effectiveFilters(parseFilters(search), applied.filters, defaultFilters());
	// The server refuses a filter that names a shelf which is gone.
	return folders.loaded ? knownShelves(found, folders.list) : found;
}

export function makeDefault(filters: LibraryFilters): Promise<unknown> {
	// Never drop the default because nothing of this choice can be kept.
	if (nothingToKeep(filters)) return Promise.resolve();
	return chooseLibraryFilter(toStored(filters));
}

/** The account's default sort of the books (or this browser's copy), null for none. */
export function defaultSort(): string | null {
	const user = session.user?.id;
	if (user === undefined) return null;
	return account.settings
		? (account.settings.library_sort ?? null)
		: loadDefaultSort(safeStorage(), user);
}
