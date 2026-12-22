// The Library's three views (Books · Series · Folders, ADR 0023): the URL state
// (`?view=series&q=&format=audio`), what each view remembers while the app runs and the last view
// kept across restarts. The filters are shared by the views (`filters.ts`). Pure (storage is passed
// in).
import { buildQuery, SORT_PATTERN } from '../url';
import { filterQuery, type LibraryFilters } from './filters';
import { parseSort, SERIES_SORTS } from './sort';

export type LibraryView = 'books' | 'series' | 'folders';
export const VIEWS: readonly LibraryView[] = ['books', 'series', 'folders'];

export interface ViewState {
	view: LibraryView;
	q: string;
	/** A sort of the view's own, `-` in front to reverse (Books and Series). */
	sort: string | null;
}

export function parseView(value: string | null): LibraryView {
	return value === 'series' || value === 'folders' ? value : 'books';
}

export function parseViewState(search: { get(name: string): string | null }): ViewState {
	const view = parseView(search.get('view'));
	const sort = search.get('sort') ?? '';
	const known =
		view === 'books'
			? SORT_PATTERN.test(sort)
			: view === 'series' && parseSort(sort, SERIES_SORTS) !== null;
	return { view, q: (search.get('q') ?? '').trim(), sort: known ? sort : null };
}

/**
 * The address of a view with its state and filters. Books is the default and is not written.
 * `markEmpty`: say "no filter" in the address, so that a default does not come back on a reload.
 */
export function viewHref(
	state: ViewState,
	filters: LibraryFilters | null = null,
	markEmpty = false
): string {
	return `/${buildQuery({
		view: state.view === 'books' ? undefined : state.view,
		q: state.q.trim(),
		sort: state.sort ?? undefined,
		...(filters ? filterQuery(filters, markEmpty) : {})
	})}`;
}

export function emptyState(view: LibraryView): ViewState {
	return { view, q: '', sort: null };
}

/** What each view had last, while the app runs. */
export class ViewMemory {
	private readonly states = new Map<LibraryView, ViewState>();
	last: LibraryView | null = null;

	remember(state: ViewState): void {
		// An address without a sort keeps the one chosen since the app was opened.
		const sort = state.sort ?? this.states.get(state.view)?.sort ?? null;
		this.states.set(state.view, { view: state.view, q: state.q, sort });
		this.last = state.view;
	}

	recall(view: LibraryView): ViewState {
		return this.states.get(view) ?? emptyState(view);
	}

	href(view: LibraryView = this.last ?? 'books', filters: LibraryFilters | null = null): string {
		return viewHref(this.recall(view), filters);
	}

	clear(): void {
		this.states.clear();
		this.last = null;
	}
}

export const viewMemory = new ViewMemory();

const LAST_VIEW_KEY = 'moreader.library.view';

export function saveLastView(storage: Storage | null, view: LibraryView): void {
	try {
		storage?.setItem(LAST_VIEW_KEY, view);
	} catch {
		// not remembered
	}
}

export function loadLastView(storage: Storage | null): LibraryView {
	try {
		return parseView(storage?.getItem(LAST_VIEW_KEY) ?? null);
	} catch {
		return 'books';
	}
}
