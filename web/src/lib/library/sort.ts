// The Library's sort (ADR 0023, 2026-12-22): a field, reversed with `-`. A reading list also has
// its own order. Pure.
import type { MessageKey } from '../i18n/index.svelte';

export const WORK_SORTS = [
	'title',
	'author',
	'added',
	'last_read',
	'published',
	'series',
	'rating'
] as const;
/** With one reading list in the filter, its own order is offered too (ADR 0036). */
export const SHELF_SORTS = ['shelf', ...WORK_SORTS] as const;
export type SortField = (typeof SHELF_SORTS)[number];

export const SORT_NAMES: Record<SortField, MessageKey> = {
	shelf: 'common.myOrder',
	title: 'common.title',
	author: 'common.author',
	added: 'web.sort.added',
	last_read: 'web.sort.lastRead',
	published: 'web.sort.published',
	series: 'common.seriesOne',
	rating: 'web.library.sorts.rating'
};

/** What each field does as it is, and reversed; `down` when it starts with the largest. */
const DIRECTIONS: Record<SortField, { down: boolean; plain: MessageKey; back: MessageKey }> = {
	shelf: { down: false, plain: 'web.sort.listOrder', back: 'web.sort.listReversed' },
	title: { down: false, plain: 'web.sort.az', back: 'web.sort.za' },
	author: { down: false, plain: 'web.sort.az', back: 'web.sort.za' },
	added: { down: true, plain: 'web.sort.newest', back: 'web.sort.oldest' },
	last_read: { down: true, plain: 'web.sort.latest', back: 'web.sort.earliest' },
	published: { down: true, plain: 'web.sort.newest', back: 'web.sort.oldest' },
	series: { down: false, plain: 'web.sort.inOrder', back: 'web.sort.reversed' },
	rating: { down: true, plain: 'web.sort.best', back: 'web.sort.lowest' }
};

export interface Sort {
	field: SortField;
	reversed: boolean;
}

/** `-added` as its parts, or null when `fields` has no such sort. */
export function parseSort(
	value: string | null | undefined,
	fields: readonly SortField[]
): Sort | null {
	if (!value) return null;
	const reversed = value.startsWith('-');
	const field = fields.find((f) => f === (reversed ? value.slice(1) : value));
	return field ? { field, reversed } : null;
}

export const sortText = (s: Sort): string => (s.reversed ? `-${s.field}` : s.field);

/** The sort after choosing `field`: the one already on is reversed. */
export function chooseSort(current: Sort, field: SortField): Sort {
	return { field, reversed: current.field === field && !current.reversed };
}

export function arrow(s: Sort): '↑' | '↓' {
	return DIRECTIONS[s.field].down === s.reversed ? '↑' : '↓';
}

export function directionKey(s: Sort): MessageKey {
	const d = DIRECTIONS[s.field];
	return s.reversed ? d.back : d.plain;
}

/**
 * The sort in force: the address, else what was chosen since the app was opened, else the
 * account's default, else by title ("My order" is only ever chosen).
 */
export function effectiveSort(
	fields: readonly SortField[],
	...choices: (string | null | undefined)[]
): Sort {
	for (const choice of choices) {
		const sort = parseSort(choice, fields);
		if (sort) return sort;
	}
	return { field: fields.includes('title') ? 'title' : fields[0], reversed: false };
}
