// The addresses of the Journal (ADR 0023): `/journal?year=&status=&review=1&q=&stats=1`, the deep
// link to an entry `?read=<id>` (`&edit=1` opens the editor), `?book=<work id>` for a book that has
// no read yet, and the Clippings view `/journal/clippings[/<id>]?kind=&work=&q=`. Pure.
import { buildQuery } from '../url';
import type { ClippingKind } from '../api/journal';

export interface JournalParams {
	year: number | null;
	status: 'finished' | 'abandoned' | null;
	/** Only entries that carry a review with text. */
	review: boolean;
	q: string;
	/** The charts are open. */
	stats: boolean;
	read: number | null;
	book: number | null;
	edit: boolean;
}

interface Search {
	get(name: string): string | null;
}

function id(value: string | null): number | null {
	return value !== null && /^[1-9][0-9]{0,15}$/.test(value) ? Number(value) : null;
}

export function parseJournalUrl(search: Search): JournalParams {
	const year = Number(search.get('year'));
	const status = search.get('status');
	return {
		year: Number.isInteger(year) && year >= 1000 && year <= 9999 ? year : null,
		status: status === 'finished' || status === 'abandoned' ? status : null,
		review: search.get('review') === '1',
		q: (search.get('q') ?? '').trim(),
		stats: search.get('stats') === '1',
		read: id(search.get('read')),
		book: id(search.get('book')),
		edit: search.get('edit') === '1'
	};
}

export function journalHref(params: Partial<JournalParams> = {}): string {
	return `/journal${buildQuery({
		year: params.year,
		status: params.status,
		review: params.review ? '1' : undefined,
		q: params.q?.trim(),
		stats: params.stats ? '1' : undefined,
		read: params.read,
		book: params.book,
		edit: params.edit ? '1' : undefined
	})}`;
}

/** Where the old `/history` and `/stats` pages go: their year and status still mean the same. */
export function redirectOld(page: 'history' | 'stats', search: Search): string {
	const old = parseJournalUrl(search);
	return page === 'stats'
		? journalHref({ year: old.year, stats: true })
		: journalHref({ year: old.year, status: old.status });
}

export const CLIPPING_KINDS: readonly ClippingKind[] = ['quote', 'region', 'page', 'moment'];

export interface ClippingParams {
	kind: ClippingKind | null;
	work: number | null;
	q: string;
}

export function parseClippingUrl(search: Search): ClippingParams {
	const kind = search.get('kind');
	return {
		kind: CLIPPING_KINDS.find((k) => k === kind) ?? null,
		work: id(search.get('work')),
		q: (search.get('q') ?? '').trim()
	};
}

export function clippingsHref(params: Partial<ClippingParams> = {}, clipping?: string): string {
	const path = clipping
		? `/journal/clippings/${encodeURIComponent(clipping)}`
		: '/journal/clippings';
	return `${path}${buildQuery({ kind: params.kind, work: params.work, q: params.q?.trim() })}`;
}
