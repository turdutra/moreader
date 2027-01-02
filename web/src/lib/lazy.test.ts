import { beforeEach, describe, expect, it, vi } from 'vitest';

const app = vi.hoisted(() => ({ newer: true, reloads: 0 }));
vi.mock('$app/state', () => ({ updated: { check: async () => app.newer } }));

const stored = new Map<string, string>();
vi.stubGlobal('sessionStorage', {
	getItem: (k: string) => stored.get(k) ?? null,
	setItem: (k: string, v: string) => void stored.set(k, v)
});
vi.stubGlobal('location', { reload: () => (app.reloads += 1) });

const { lazy } = await import('./lazy');

const gone = () => Promise.reject(new Error('404'));
const settle = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
	stored.clear();
	app.newer = true;
	app.reloads = 0;
});

describe('code that is loaded when it is needed', () => {
	it('comes', async () => {
		expect(await lazy(async () => 7)).toBe(7);
	});

	it('loads the page again when the server was updated', async () => {
		void lazy(gone);
		await settle();
		expect(app.reloads).toBe(1);
	});

	it('does not load it for ever when what comes is still the old page', async () => {
		void lazy(gone);
		await settle();
		await expect(lazy(gone)).rejects.toThrow('Cannot reach the server.');
		expect(app.reloads).toBe(1);
	});

	it('says that the server is away when it is', async () => {
		app.newer = false;
		await expect(lazy(gone)).rejects.toThrow('Cannot reach the server.');
		expect(app.reloads).toBe(0);
	});
});
