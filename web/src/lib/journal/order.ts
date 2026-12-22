// The two orders of a book's clippings: newest first, or as they come in the book. Pure.
import type { ClippingInfo } from '../api/journal';
import { parseLocator } from '../reader/locator';
import type { ClippingOrder } from './url';

/** How far into its item a clipping is: a page, a second or a fraction of the text. */
function place(c: ClippingInfo): number {
	if (typeof c.position_s === 'number') return c.position_s;
	if (typeof c.page_index === 'number') return c.page_index;
	return parseLocator(c.locator)?.locations?.totalProgression ?? 0;
}

/** A sorted copy. In book order the items (formats) of the book stay together. */
export function orderClippings<T extends ClippingInfo>(list: T[], order: ClippingOrder): T[] {
	const newest = (a: T, b: T) => b.created_at - a.created_at || a.id.localeCompare(b.id);
	if (order === 'newest') return [...list].sort(newest);
	const item = (c: T) => c.item_id ?? Number.MAX_SAFE_INTEGER;
	return [...list].sort((a, b) => item(a) - item(b) || place(a) - place(b) || newest(b, a));
}
