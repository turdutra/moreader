// Signing out: what is finished first, and a server that cannot be told.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from './api/client';

const server = vi.hoisted(() => ({
	calls: [] as string[],
	logout: null as Error | null,
	signedIn: true
}));
vi.mock('./api/auth', () => ({
	getMe: async () => {
		server.calls.push('me');
		return server.signedIn ? { id: 1, username: 'a', role: 'user' } : null;
	},
	login: async () => ({ id: 2, username: 'b', role: 'user' }),
	logout: async () => {
		server.calls.push('logout');
		if (server.logout) throw server.logout;
		server.signedIn = false;
	},
	setup: vi.fn(),
	signOutDevices: vi.fn()
}));
vi.mock('./api/info', () => ({ getServerInfo: async () => ({ setup_required: false }) }));
vi.mock('./api/settings', () => ({
	getSettings: async () => ({ setup_done: true }),
	updateSettings: vi.fn()
}));

const stored = new Map<string, string>();
vi.stubGlobal('localStorage', {
	getItem: (k: string) => stored.get(k) ?? null,
	setItem: (k: string, v: string) => void stored.set(k, v),
	removeItem: (k: string) => void stored.delete(k)
});

const { beforeSignOut, loadSession, session, signIn, signOut } = await import('./session.svelte');

beforeEach(async () => {
	stored.clear();
	server.logout = null;
	server.signedIn = true;
	await loadSession();
	server.calls.length = 0;
});

describe('signing out', () => {
	it('finishes what needs the session before it ends', async () => {
		beforeSignOut(async () => void server.calls.push('the place in the audiobook'));
		await signOut();
		expect(server.calls).toEqual(['the place in the audiobook', 'logout']);
		expect(session.user).toBeNull();
	});

	it('ends the session at the next start when the server was away, before anything is shown', async () => {
		server.logout = new ApiError(0, 'network', 'away');
		await signOut();
		expect(session.user).toBeNull();
		// Still away: nobody is let in.
		await loadSession();
		expect(session.phase).toBe('error');
		expect(session.user).toBeNull();
		server.logout = null;
		server.calls.length = 0;
		await loadSession();
		expect(server.calls.slice(-2)).toEqual(['logout', 'me']);
		expect(session.phase).toBe('ready');
		expect(session.user).toBeNull();
	});

	it('does not end the session of who signed in since', async () => {
		server.logout = new ApiError(0, 'network', 'away');
		await signOut();
		await signIn({ username: 'b', password: 'secret-pass' });
		server.calls.length = 0;
		await loadSession();
		expect(server.calls).toEqual(['me']);
		expect(session.user).not.toBeNull();
	});

	it('takes a session that is gone already as ended', async () => {
		server.logout = new ApiError(401, 'unauthorized', 'gone');
		await signOut();
		server.calls.length = 0;
		await loadSession();
		expect(server.calls).toEqual(['me']);
	});
});
