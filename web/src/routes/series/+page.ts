// The list of series is a view of the Library now (ADR 0023): `/?view=series`.
import { redirect } from '@sveltejs/kit';
import { parseViewState, viewHref } from '../../lib/library/view';

export function load({ url }) {
	redirect(307, viewHref({ ...parseViewState(url.searchParams), view: 'series' }));
}
