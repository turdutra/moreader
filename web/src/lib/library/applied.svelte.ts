// The filters applied since the app was opened and the account's default (ADR 0023, amendment).
import { account, chooseLibraryFilter } from '../account.svelte';
import { safeStorage } from '../dictionary/language';
import { session } from '../session.svelte';
import {
	effectiveFilters,
	fromStored,
	loadDefault,
	parseFilters,
	toStored,
	type LibraryFilters
} from './filters';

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
export function currentFilters(search: { get(name: string): string | null }): LibraryFilters {
	return effectiveFilters(parseFilters(search), applied.filters, defaultFilters());
}

export function makeDefault(filters: LibraryFilters): Promise<unknown> {
	return chooseLibraryFilter(toStored(filters));
}
