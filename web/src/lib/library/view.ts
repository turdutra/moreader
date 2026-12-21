// The Library's three views (Books · Series · Folders, ADR 0023): the URL state
// (`?view=series&kind=audio&q=`), what each view remembers while the app runs, the last view kept
// across restarts, the filter the chips mean, and when the chips row hides. Pure (storage is
// passed in).
import { libraryHref, parseLibraryFilter, type LibraryFilter } from '../url';

export type LibraryView = 'books' | 'series' | 'folders';
export const VIEWS: readonly LibraryView[] = ['books', 'series', 'folders'];

export interface ViewState extends LibraryFilter {
	view: LibraryView;
}

export function parseView(value: string | null): LibraryView {
	return value === 'series' || value === 'folders' ? value : 'books';
}

export function parseViewState(search: { get(name: string): string | null }): ViewState {
	return { view: parseView(search.get('view')), ...parseLibraryFilter(search) };
}

/** The address of a view with its state. Books is the default and is not written. */
export function viewHref(state: ViewState): string {
	const query = libraryHref(state).slice(1);
	if (state.view === 'books') return `/${query}`;
	return `/?view=${state.view}${query ? `&${query.slice(1)}` : ''}`;
}

export function emptyState(view: LibraryView): ViewState {
	return { view, q: '', kind: null, library: null };
}

/** What each view had last, while the app runs. */
export class ViewMemory {
	private readonly states = new Map<LibraryView, ViewState>();
	last: LibraryView | null = null;

	remember(state: ViewState): void {
		this.states.set(state.view, { ...state });
		this.last = state.view;
	}

	recall(view: LibraryView): ViewState {
		return this.states.get(view) ?? emptyState(view);
	}

	href(view: LibraryView = this.last ?? 'books'): string {
		return viewHref(this.recall(view));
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

// --- the chips ---

/** The kinds the "Ebooks" chip means. */
export const EBOOK_KINDS = ['epub', 'mobi', 'fb2', 'pdf'] as const;

export function kindCondition(kind: string): Record<string, unknown> {
	return { kind: kind === 'ebook' ? [...EBOOK_KINDS] : kind };
}

/**
 * The filter JSON of the chips: the format chip and the custom filter, after `first` (a series or
 * folder to stay inside). Null when nothing narrows.
 */
export function chipFilter(
	chips: { kind: string | null; filter?: string | null },
	first: unknown[] = []
): unknown | null {
	const parts: unknown[] = [...first];
	if (chips.kind) parts.push(kindCondition(chips.kind));
	if (chips.filter) {
		try {
			parts.push(JSON.parse(chips.filter));
		} catch {
			// not JSON: parseLibraryFilter does not let one through
		}
	}
	if (parts.length === 0) return null;
	return parts.length === 1 && first.length === 0 ? parts[0] : { all: parts };
}

export function chipsActive(chips: { kind: string | null; filter?: string | null }): boolean {
	return chips.kind !== null || !!chips.filter;
}

// --- hiding the chips row while scrolling ---

const TOP_ZONE = 80;
const SLACK = 6;

export interface ScrollState {
	y: number;
	hidden: boolean;
}

/** Hidden while scrolling down, back when scrolling up, always there near the top. */
export function scrolled(state: ScrollState, y: number): ScrollState {
	if (y <= TOP_ZONE) return { y, hidden: false };
	if (y > state.y + SLACK) return { y, hidden: true };
	if (y < state.y - SLACK) return { y, hidden: false };
	return state;
}
