// Pure helpers for URLs and query strings.

type QueryValue = string | number | boolean | string[] | null | undefined;

/**
 * `{a: 'x y', b: undefined, c: ''}` -> `?a=x+y`. Empty, null and undefined values are left out; a
 * list repeats its name.
 */
export function buildQuery(params: Record<string, QueryValue>): string {
	const search = new URLSearchParams();
	for (const [key, value] of Object.entries(params)) {
		if (value === undefined || value === null || value === '') continue;
		if (Array.isArray(value)) value.forEach((v) => search.append(key, v));
		else search.set(key, String(value));
	}
	const text = search.toString();
	return text === '' ? '' : `?${text}`;
}

/** The sort keys of the works list and of the Library (`shelf`, ADR 0036), each also reversed. */
export const SORT_PATTERN = /^-?(title|author|added|published|series|rating|last_read|shelf)$/;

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
