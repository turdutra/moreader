import { describe, expect, it } from 'vitest';
import table from '../../../../fixtures/comic-hidden.json';
import { preloadPages } from './comic';
import {
	nextInOrder,
	ordinal,
	readingOrder,
	spreadsOf,
	storedPlace,
	unhidden
} from './hiddenPages';

describe.each(table.cases)('hidden pages: $name', (c) => {
	const pages = Array.from({ length: c.count }, (_, i) => ({ hidden: c.hidden.includes(i) }));
	const order = readingOrder(pages, c.show, c.peek);

	it('turns through the right pages', () => {
		expect(order).toEqual(c.order);
		expect(spreadsOf(order, { double: true })).toEqual(c.double);
	});

	it('opens and saves a place', () => {
		for (const [from, to] of c.open) expect(nextInOrder(order, from)).toBe(to);
		for (const [from, to] of c.store) expect(storedPlace(pages, from).page).toBe(to);
		for (const [page, percent] of c.percent) expect(storedPlace(pages, page).percent).toBe(percent);
	});

	it('counts what is left', () => {
		const left = unhidden(pages);
		for (const [page, n] of c.left) expect(left.length - ordinal(left, page)).toBe(n);
	});
});

describe('preloading', () => {
	it('fetches the pages that will be shown, not the hidden ones', () => {
		const spreads = spreadsOf([0, 2, 3, 6, 7], { double: false });
		expect(preloadPages(spreads, 1)).toEqual([3, 6, 7, 0]);
	});
});
