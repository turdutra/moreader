// The history page is part of the Journal now (ADR 0023).
import { redirect } from '@sveltejs/kit';
import { redirectOld } from '../../lib/journal/url';

export function load({ url }) {
	redirect(307, redirectOld('history', url.searchParams));
}
