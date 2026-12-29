// The address of the Library (ADR 0023 and 0036): search, sort and filters, and what was on since
// the app was opened. Pure.
import { buildQuery, SORT_PATTERN } from '../url';
import { filterQuery, type LibraryFilters } from './filters';

export interface ViewState {
	q: string;
	/** The sort of the books, `-` in front to reverse. */
	sort: string | null;
}

export function parseViewState(search: { get(name: string): string | null }): ViewState {
	const view = search.get('view');
	let sort = search.get('sort') ?? '';
	// An old address of the Series view: what was its name is the title now.
	if (view === 'series') sort = sort.replace(/^(-?)name$/, '$1title');
	// The search of the old Folders view looked for folder names, not books.
	const q = view === 'folders' ? '' : (search.get('q') ?? '').trim();
	return { q, sort: view !== 'folders' && SORT_PATTERN.test(sort) ? sort : null };
}

/**
 * The address of the Library with its state and filters. `markEmpty`: say "no filter" in the
 * address, so that a default does not come back on a reload.
 */
export function viewHref(
	state: ViewState,
	filters: LibraryFilters | null = null,
	markEmpty = false
): string {
	return `/${buildQuery({
		q: state.q.trim(),
		sort: state.sort ?? undefined,
		...(filters ? filterQuery(filters, markEmpty) : {})
	})}`;
}

/** What the Library showed last, while the app runs. */
export class ViewMemory {
	private state: ViewState = { q: '', sort: null };

	remember(state: ViewState): void {
		// An address without a sort keeps the one chosen since the app was opened.
		this.state = { q: state.q, sort: state.sort ?? this.state.sort };
	}

	recall(): ViewState {
		return this.state;
	}

	href(filters: LibraryFilters | null = null): string {
		return viewHref(this.state, filters);
	}

	clear(): void {
		this.state = { q: '', sort: null };
	}
}

export const viewMemory = new ViewMemory();
