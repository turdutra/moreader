// Series are cards among the books of the Library now (ADR 0034).
import { redirect } from '@sveltejs/kit';
import { parseFilters } from '../../lib/library/filters';
import { parseViewState, viewHref } from '../../lib/library/view';

export function load({ url }) {
	const old = new URLSearchParams(url.searchParams);
	old.set('view', 'series');
	redirect(307, viewHref(parseViewState(old), parseFilters(url.searchParams)));
}
