import { describe, expect, it } from 'vitest';
import { buildQuery, guardRedirect, libraryHref, parseLibraryFilter, safeNext } from './url';

describe('buildQuery', () => {
	it('encodes values and skips empty ones', () => {
		expect(buildQuery({ q: 'war & peace', kind: undefined, x: '', n: 0, o: null })).toBe(
			'?q=war+%26+peace&n=0'
		);
	});
	it('gives an empty string without parameters', () => {
		expect(buildQuery({})).toBe('');
		expect(buildQuery({ q: '' })).toBe('');
	});
});

describe('library filter', () => {
	it('reads q and a valid kind from the URL', () => {
		expect(parseLibraryFilter(new URLSearchParams('q=%20dune%20&kind=audio'))).toEqual({
			q: 'dune',
			kind: 'audio',
			library: null,
			filter: null,
			sort: null,
			hidden: false
		});
	});
	it('knows the formats of ADR 0012', () => {
		for (const kind of ['comic', 'mobi', 'fb2'])
			expect(parseLibraryFilter(new URLSearchParams(`kind=${kind}`)).kind).toBe(kind);
	});
	it('ignores an unknown kind', () => {
		expect(parseLibraryFilter(new URLSearchParams('kind=docx'))).toEqual({
			q: '',
			kind: null,
			library: null,
			filter: null,
			sort: null,
			hidden: false
		});
	});
	it('reads a library id and ignores anything that is not a positive whole number', () => {
		const library = (text: string) => parseLibraryFilter(new URLSearchParams(text)).library;
		expect(library('library=3')).toBe(3);
		for (const bad of ['library=', 'library=0', 'library=-1', 'library=1.5', 'library=abc'])
			expect(library(bad), bad).toBeNull();
		expect(library('library=99999999999999999999')).toBeNull();
	});
	it('builds the page URL, with no ? for an empty filter', () => {
		expect(libraryHref({ q: '', kind: null, library: null })).toBe('/');
		expect(libraryHref({ q: ' dune ', kind: 'epub', library: null })).toBe('/?q=dune&kind=epub');
		expect(libraryHref({ q: '', kind: null, library: 2 })).toBe('/?library=2');
	});
});

describe('library filter of ADR 0014', () => {
	const parse = (text: string) => parseLibraryFilter(new URLSearchParams(text));

	it('reads a JSON filter, a sort and the hidden switch', () => {
		const filter = '{"all":[{"kind":"epub"}]}';
		const got = parse(`filter=${encodeURIComponent(filter)}&sort=-title&hidden=1`);
		expect(got.filter).toBe(filter);
		expect(got.sort).toBe('-title');
		expect(got.hidden).toBe(true);
	});

	it('ignores a filter that is not a JSON object, or too long', () => {
		for (const bad of ['filter=nope', 'filter=%5B1%5D', 'filter=5', 'filter='])
			expect(parse(bad).filter, bad).toBeNull();
		expect(
			parse(`filter=${encodeURIComponent(JSON.stringify({ all: 'x'.repeat(9000) }))}`).filter
		).toBeNull();
	});

	it('ignores an unknown sort and any hidden value but 1', () => {
		expect(parse('sort=popularity').sort).toBeNull();
		expect(parse('sort=--title').sort).toBeNull();
		for (const ok of ['title', '-title', 'added', 'series', 'rating', '-last_read'])
			expect(parse(`sort=${ok}`).sort).toBe(ok);
		expect(parse('hidden=true').hidden).toBe(false);
	});

	it('writes them back, leaving out what is not set', () => {
		const base = { q: '', kind: null, library: null } as const;
		expect(libraryHref({ ...base, filter: null, sort: null, hidden: false })).toBe('/');
		expect(libraryHref({ ...base, filter: '{"all":[]}', sort: 'added', hidden: true })).toBe(
			'/?filter=%7B%22all%22%3A%5B%5D%7D&sort=added&hidden=1'
		);
	});

	it('survives a round trip through the URL', () => {
		const f = {
			q: 'dune',
			kind: 'epub' as const,
			library: 2,
			filter: '{"any":[{"tag":"a&b"}]}',
			sort: '-rating',
			hidden: true
		};
		const href = libraryHref(f);
		expect(parse(href.slice(href.indexOf('?') + 1))).toEqual(f);
	});
});

describe('safeNext', () => {
	it('keeps paths on this site', () => {
		expect(safeNext('/works/3?x=1')).toBe('/works/3?x=1');
	});
	it('refuses everything else', () => {
		expect(safeNext('https://evil.example/')).toBe('/');
		expect(safeNext('//evil.example')).toBe('/');
		expect(safeNext('/\\evil.example')).toBe('/');
		expect(safeNext('javascript:alert(1)')).toBe('/');
		expect(safeNext('')).toBe('/');
		expect(safeNext(null)).toBe('/');
	});
});

describe('guardRedirect', () => {
	const out = { setupRequired: false, loggedIn: false, isAdmin: false };
	const user = { setupRequired: false, loggedIn: true, isAdmin: false };
	const admin = { setupRequired: false, loggedIn: true, isAdmin: true };

	it('sends everything to /setup while there are no users', () => {
		const fresh = { ...out, setupRequired: true };
		expect(guardRedirect('/', fresh)).toBe('/setup');
		expect(guardRedirect('/login', fresh)).toBe('/setup');
		expect(guardRedirect('/setup', fresh)).toBeNull();
	});

	it('sends visitors without a session to /login and remembers the page', () => {
		expect(guardRedirect('/settings', out)).toBe('/login?next=%2Fsettings');
		expect(guardRedirect('/', out, '/?q=dune')).toBe('/login?next=%2F%3Fq%3Ddune');
		expect(guardRedirect('/', out)).toBe('/login');
		expect(guardRedirect('/login', out)).toBeNull();
		expect(guardRedirect('/setup', out)).toBe('/login');
	});

	it('lets anyone open an invite link, except before the setup', () => {
		for (const who of [out, user, admin]) {
			expect(guardRedirect('/invite/abc-_123', who)).toBeNull();
		}
		expect(guardRedirect('/invite/abc', { ...out, setupRequired: true })).toBe('/setup');
		// Only the page of a code, nothing else that starts that way.
		expect(guardRedirect('/invite', out)).toBe('/login?next=%2Finvite');
		expect(guardRedirect('/invite/a/b', out)).toBe('/login?next=%2Finvite%2Fa%2Fb');
		expect(guardRedirect('/invited', out)).toBe('/login?next=%2Finvited');
	});

	it('keeps signed-in users away from /login and /setup', () => {
		expect(guardRedirect('/login', user)).toBe('/');
		expect(guardRedirect('/setup', user)).toBe('/');
		expect(guardRedirect('/works/1', user)).toBeNull();
	});

	it('sends a user who just logged in to the page they came from, if safe', () => {
		expect(guardRedirect('/login', user, '/login', '/settings')).toBe('/settings');
		expect(guardRedirect('/login', user, '/login', 'https://evil.example')).toBe('/');
	});

	it('lets only admins into /admin', () => {
		expect(guardRedirect('/admin', user)).toBe('/');
		expect(guardRedirect('/admin', admin)).toBeNull();
	});
});

describe('guardRedirect and the first-login setup (ADR 0025)', () => {
	const fresh = { setupRequired: false, loggedIn: true, isAdmin: false, needsSetup: true };
	const done = { ...fresh, needsSetup: false };

	it('sends a new account to /welcome and remembers where it was going', () => {
		expect(guardRedirect('/', fresh)).toBe('/welcome');
		expect(guardRedirect('/settings', fresh)).toBe('/welcome?next=%2Fsettings');
		expect(guardRedirect('/login', fresh, '/login?next=%2Fstats', '/stats')).toBe(
			'/welcome?next=%2Fstats'
		);
		expect(guardRedirect('/welcome', fresh)).toBeNull();
		// An invite link is finished before anything else.
		expect(guardRedirect('/invite/abc', fresh)).toBeNull();
	});

	it('leaves /welcome once the setup is done, and never shows it again', () => {
		expect(guardRedirect('/welcome', done)).toBe('/');
		expect(guardRedirect('/welcome', done, '/welcome?next=%2Fstats', '/stats')).toBe('/stats');
		expect(guardRedirect('/welcome', done, '/welcome', '//evil.example')).toBe('/');
		expect(guardRedirect('/', done)).toBeNull();
	});

	it('asks a visitor without a session to sign in first', () => {
		const out = { setupRequired: false, loggedIn: false, isAdmin: false };
		expect(guardRedirect('/welcome', out)).toBe('/login');
	});
});
