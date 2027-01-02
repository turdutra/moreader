// Hidden pages (ADR 0039 slice 13): the credits and advertisements a person hid are skipped. A page keeps its
// number; what is on screen is taken from the list of those that are left. The app has the same rules
// (`HiddenPages.kt`), and both are checked against fixtures/comic-hidden.json.
import { buildSpreads, type SpreadOptions } from './comic';
import { clampUnit, percentOf } from './locator';

export interface MayBeHidden {
	hidden?: boolean;
}

/** The pages that are not hidden; all of them when every one is. */
export function unhidden(pages: readonly MayBeHidden[]): number[] {
	const all = pages.map((_, i) => i);
	const left = all.filter((i) => !pages[i].hidden);
	return left.length > 0 ? left : all;
}

/**
 * The pages the reader turns through: all with `show`, else those not hidden, and `peek`, a hidden page that was
 * asked for (a bookmark or a clipping on it).
 */
export function readingOrder(
	pages: readonly MayBeHidden[],
	show: boolean,
	peek: number | null = null
): number[] {
	if (show) return pages.map((_, i) => i);
	const order = unhidden(pages);
	if (peek === null || peek < 0 || peek >= pages.length || order.includes(peek)) return order;
	return [...order, peek].sort((a, b) => a - b);
}

/** `page`, or the next one in `order` when it is not in it; the last one past the end. */
export function nextInOrder(order: readonly number[], page: number): number {
	return order.find((i) => i >= page) ?? order[order.length - 1] ?? 0;
}

/** Where `page` is in `order`, counting from 1. */
export function ordinal(order: readonly number[], page: number): number {
	const at = order.indexOf(nextInOrder(order, page));
	return at + 1;
}

/**
 * What is saved for a reader on `page`: a page that is not hidden, and the percent among those, so that
 * the last of them is the end.
 */
export function storedPlace(
	pages: readonly MayBeHidden[],
	page: number
): { page: number; percent: number } {
	const order = unhidden(pages);
	const stored = nextInOrder(order, page);
	return {
		page: stored,
		percent: order.length === 0 ? 0 : percentOf(clampUnit(ordinal(order, stored) / order.length))
	};
}

/** The spreads over the pages of `order`, as page numbers. */
export function spreadsOf(order: readonly number[], options: SpreadOptions): number[][] {
	const wide = options.isWide;
	const split = options.split;
	return buildSpreads(order.length, {
		...options,
		isWide: wide ? (i) => wide(order[i]) : undefined,
		split: split ? (i) => split(order[i]) : undefined
	}).map((spread) => spread.map((i) => order[i]));
}
