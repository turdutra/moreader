// The Library's two views (Books · Folders, ADR 0023 and 0034): the URL state
// (`?view=folders&q=&format=audio`), what each view remembers while the app runs and the last view
// kept across restarts. The filters are shared by the views (`filters.ts`). Pure (storage is passed
// in).
import { buildQuery, SORT_PATTERN } from '../url';
import { filterQuery, type LibraryFilters } from './filters';

export type LibraryView = 'books' | 'folders';
export const VIEWS: readonly LibraryView[] = ['books', 'folders'];

export interface ViewState {
	view: LibraryView;
	q: string;
	/** The sort of the books, `-` in front to reverse. */
	sort: string | null;
}

export function parseView(value: string | null): LibraryView {
	return value === 'folders' ? value : 'books';
}

export function parseViewState(search: { get(name: string): string | null }): ViewState {
	const view = parseView(search.get('view'));
	let sort = search.get('sort') ?? '';
	// An old address of the Series view: what was its name is the title now.
	if (search.get('view') === 'series') sort = sort.replace(/^(-?)name$/, '$1title');
	const known = view === 'books' && SORT_PATTERN.test(sort);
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
