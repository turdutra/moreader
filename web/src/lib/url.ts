// Pure helpers for URLs and query strings.
import type { ItemKind } from './api/works';

type QueryValue = string | number | boolean | null | undefined;

/** `{a: 'x y', b: undefined, c: ''}` -> `?a=x+y`. Empty, null and undefined values are left out. */
export function buildQuery(params: Record<string, QueryValue>): string {
	const search = new URLSearchParams();
	for (const [key, value] of Object.entries(params)) {
		if (value === undefined || value === null || value === '') continue;
		search.set(key, String(value));
	}
	const text = search.toString();
	return text === '' ? '' : `?${text}`;
}

export interface LibraryFilter {
	q: string;
	kind: ItemKind | null;
	/** Id of one library (`?library=3`), or null for all of them. */
	library: number | null;
}

const KINDS: readonly string[] = ['epub', 'pdf', 'audio', 'comic', 'mobi', 'fb2'];

/** Read the search text, the kind and the library filter from the library page URL. */
export function parseLibraryFilter(search: { get(name: string): string | null }): LibraryFilter {
	const kind = search.get('kind');
	const library = search.get('library');
	return {
		q: (search.get('q') ?? '').trim(),
		kind: kind !== null && KINDS.includes(kind) ? (kind as ItemKind) : null,
		library: library !== null && /^[1-9][0-9]{0,15}$/.test(library) ? Number(library) : null
	};
}

/** The library page URL for a filter (no `?` when the filter is empty). */
export function libraryHref(filter: LibraryFilter): string {
	return `/${buildQuery({ q: filter.q.trim(), kind: filter.kind, library: filter.library })}`;
}

/**
 * A `?next=` value that is safe to navigate to: a path on this site. Anything else (another
 * origin, `//host`, a backslash trick, no value) gives `/`.
 */
export function safeNext(value: string | null | undefined): string {
	if (!value || !value.startsWith('/') || value.startsWith('//') || value.includes('\\'))
		return '/';
	// eslint-disable-next-line no-control-regex
	if (/[\u0000-\u001f]/.test(value)) return '/';
	return value;
}

export interface SessionView {
	setupRequired: boolean;
	loggedIn: boolean;
	isAdmin: boolean;
}

const PUBLIC_PATHS = ['/login', '/setup'];
const ADMIN_PATHS = ['/admin', '/inbox'];

/**
 * Where the current page must send the visitor, or `null` if they may stay.
 * - no users yet: only /setup;
 * - not signed in: only /login (with `?next=` to come back);
 * - signed in: not /login or /setup; /admin and /inbox only for admins.
 * `returnTo` is the full path and query of the page, used for `?next=`; `next` is the `?next=` of
 * the page itself, where a signed-in user on /login goes.
 */
export function guardRedirect(
	pathname: string,
	session: SessionView,
	returnTo: string = pathname,
	next: string | null = null
): string | null {
	if (session.setupRequired) return pathname === '/setup' ? null : '/setup';
	if (!session.loggedIn) {
		if (pathname === '/login') return null;
		if (pathname === '/setup') return '/login';
		const back = safeNext(returnTo);
		return `/login${buildQuery({ next: back === '/' ? undefined : back })}`;
	}
	if (PUBLIC_PATHS.includes(pathname)) return safeNext(next);
	if (ADMIN_PATHS.includes(pathname) && !session.isAdmin) return '/';
	return null;
}
