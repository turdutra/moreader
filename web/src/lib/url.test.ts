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
			library: null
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
			library: null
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

	it('keeps signed-in users away from /login and /setup', () => {
		expect(guardRedirect('/login', user)).toBe('/');
		expect(guardRedirect('/setup', user)).toBe('/');
		expect(guardRedirect('/works/1', user)).toBeNull();
	});

	it('sends a user who just logged in to the page they came from, if safe', () => {
		expect(guardRedirect('/login', user, '/login', '/settings')).toBe('/settings');
		expect(guardRedirect('/login', user, '/login', 'https://evil.example')).toBe('/');
	});

	it('lets only admins into /admin and /inbox', () => {
		expect(guardRedirect('/admin', user)).toBe('/');
		expect(guardRedirect('/admin', admin)).toBeNull();
		expect(guardRedirect('/inbox', user)).toBe('/');
		expect(guardRedirect('/inbox', admin)).toBeNull();
	});
});
