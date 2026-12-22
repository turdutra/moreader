// The list of series is a view of the Library now (ADR 0023): `/?view=series`.
import { redirect } from '@sveltejs/kit';
import { parseFilters } from '../../lib/library/filters';
import { parseViewState, viewHref } from '../../lib/library/view';

export function load({ url }) {
	const state = { ...parseViewState(url.searchParams), view: 'series' as const };
	redirect(307, viewHref(state, parseFilters(url.searchParams)));
}
