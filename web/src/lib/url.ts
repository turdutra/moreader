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

/** A format chip: one kind, or every ebook kind together. */
export type ChipKind = ItemKind | 'ebook';

export interface LibraryFilter {
	q: string;
	kind: ChipKind | null;
	/** Id of one library (`?library=3`), or null for all of them. */
	library: number | null;
	/** A custom filter (ADR 0014) as JSON text: `?filter={"all":[...]}`. */
	filter?: string | null;
	/** `title`, `added`, `series`, `rating` or `last_read`, `-` in front to reverse (`?sort=`). */
	sort?: string | null;
	/** Show the works I hid, marked (`?hidden=1`). */
	hidden?: boolean;
	/** Admins: only the books whose metadata needs review (`?review=1`). */
	review?: boolean;
}

const KINDS: readonly string[] = ['ebook', 'epub', 'pdf', 'audio', 'comic', 'mobi', 'fb2'];

/** The sort keys of the works list (ADR 0014), each also with a `-` in front. */
export const SORT_PATTERN = /^-?(title|added|series|rating|last_read)$/;

const MAX_FILTER_PARAM = 8000;

/** A `?filter=` value that is a JSON object (the server checks what is in it), or null. */
function filterText(value: string | null): string | null {
	if (value === null || value.length === 0 || value.length > MAX_FILTER_PARAM) return null;
	try {
		const parsed: unknown = JSON.parse(value);
		return typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed) ? value : null;
	} catch {
		return null;
	}
}

/** Read the search text, the kind, the library and the ADR 0014 parameters from the library page URL. */
export function parseLibraryFilter(search: { get(name: string): string | null }): LibraryFilter {
	const kind = search.get('kind');
	const library = search.get('library');
	const sort = search.get('sort');
	return {
		q: (search.get('q') ?? '').trim(),
		kind: kind !== null && KINDS.includes(kind) ? (kind as ChipKind) : null,
		library: library !== null && /^[1-9][0-9]{0,15}$/.test(library) ? Number(library) : null,
		filter: filterText(search.get('filter')),
		sort: sort !== null && SORT_PATTERN.test(sort) ? sort : null,
		hidden: search.get('hidden') === '1',
		review: search.get('review') === '1' || undefined
	};
}

/** The library page URL for a filter (no `?` when the filter is empty). */
export function libraryHref(filter: LibraryFilter): string {
	return `/${buildQuery({
		q: filter.q.trim(),
		kind: filter.kind,
		library: filter.library,
		filter: filter.filter ?? undefined,
		sort: filter.sort ?? undefined,
		hidden: filter.hidden ? '1' : undefined,
		review: filter.review ? '1' : undefined
	})}`;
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
	/** The account has not been through the first-login setup (ADR 0025). */
	needsSetup?: boolean;
}

const PUBLIC_PATHS = ['/login', '/setup'];
const ADMIN_PATHS = ['/admin'];

/** The page of an invite link (ADR 0021): usable without an account. */
function isInvitePath(pathname: string): boolean {
	return /^\/invite\/[^/]+\/?$/.test(pathname);
}

/**
 * Where the current page must send the visitor, or `null` if they may stay.
 * - no users yet: only /setup;
 * - not signed in: only /login (with `?next=` to come back), and invite links;
 * - signed in: not /login or /setup; /admin only for admins. Invite links stay (the page says
 *   that one is signed in). A new account goes to /welcome first (with `?next=`), and only then.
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
		if (pathname === '/login' || isInvitePath(pathname)) return null;
		if (pathname === '/setup' || pathname === '/welcome') return '/login';
		const back = safeNext(returnTo);
		return `/login${buildQuery({ next: back === '/' ? undefined : back })}`;
	}
	if (session.needsSetup) {
		if (pathname === '/welcome' || isInvitePath(pathname)) return null;
		const back = safeNext(PUBLIC_PATHS.includes(pathname) ? next : returnTo);
		return `/welcome${buildQuery({ next: back === '/' ? undefined : back })}`;
	}
	if (pathname === '/welcome' || PUBLIC_PATHS.includes(pathname)) return safeNext(next);
	if (ADMIN_PATHS.includes(pathname) && !session.isAdmin) return '/';
	return null;
}
