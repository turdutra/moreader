// Comic bookmarks (ADR 0014): helpers for the reader's bookmark button and list. Pure and tested.
import type { Bookmark } from '../api/organise';

/** Bookmarks in page order (then oldest first). Bookmarks without a page go last. */
export function sortBookmarks(list: readonly Bookmark[]): Bookmark[] {
	return [...list].sort(
		(a, b) =>
			(a.page ?? Number.POSITIVE_INFINITY) - (b.page ?? Number.POSITIVE_INFINITY) ||
			(a.created_at ?? 0) - (b.created_at ?? 0)
	);
}

/** My bookmark on a page (1-based), if there is one. */
export function bookmarkOnPage(list: readonly Bookmark[], page: number): Bookmark | null {
	return list.find((b) => b.page === page) ?? null;
}

/** The pages (1-based) that have a bookmark. */
export function bookmarkedPages(list: readonly Bookmark[]): Set<number> {
	return new Set(list.flatMap((b) => (typeof b.page === 'number' ? [b.page] : [])));
}

/** The list with a bookmark added (or the same page replaced, the server answers with the old one). */
export function withBookmark(list: readonly Bookmark[], added: Bookmark): Bookmark[] {
	return sortBookmarks([...list.filter((b) => b.id !== added.id && b.page !== added.page), added]);
}

export function withoutBookmark(list: readonly Bookmark[], id: string): Bookmark[] {
	return list.filter((b) => b.id !== id);
}
