import { describe, expect, it } from 'vitest';
import { buildQuery, guardRedirect, safeNext } from './url';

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
