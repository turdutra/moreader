// A visit (a clipping opened, a moment played) must not move the saved position.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type * as ProgressApi from '../api/progress';

const put = vi.fn(async () => ({ kind: 'stored' }) as never);
const keepalive = vi.fn();
vi.mock('../api/progress', async (original) => ({
	...(await original<typeof ProgressApi>()),
	putProgress: (...args: unknown[]) => put(...(args as [])),
	putProgressKeepalive: (...args: unknown[]) => keepalive(...args)
}));

import { createProgressSaver } from './progressSaver';
import { isSwipe, noInput, userTurned } from './turn';
import {
	endVisit,
	goBack,
	keepPlace,
	leaveItem,
	looking,
	startLook,
	startVisit,
	visiting
} from './visit.svelte';

const listeners = new Map<string, () => void>();
const body = (page: number) => ({ locator: { page }, percent: page, updated_at: page });

beforeEach(() => {
	vi.useFakeTimers();
	put.mockClear();
	keepalive.mockClear();
	const target = {
		addEventListener: (name: string, f: () => void) => listeners.set(name, f),
		removeEventListener: () => {}
	};
	vi.stubGlobal('window', target);
	vi.stubGlobal('document', { ...target, visibilityState: 'visible' });
});

afterEach(() => {
	endVisit(1);
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

describe('visiting', () => {
	it('blocks every save until it ends, also the one of a closing page', async () => {
		const saver = createProgressSaver(1, { delayMs: 10 });
		startVisit(1, () => {});
		saver.save(body(9));
		await vi.advanceTimersByTimeAsync(60_000);
		listeners.get('pagehide')!();
		saver.dispose();
		await vi.advanceTimersByTimeAsync(60_000);
		expect(put).not.toHaveBeenCalled();
		expect(keepalive).not.toHaveBeenCalled();
	});

	it('sends the place of a page that closes in the middle of a save, and again when it comes back', async () => {
		put.mockImplementationOnce(() => Promise.reject(new Error('the page went away')));
		const saver = createProgressSaver(1, { delayMs: 10 });
		saver.save(body(7));
		vi.advanceTimersByTime(10);
		expect(put).toHaveBeenCalledTimes(1);
		listeners.get('pagehide')!();
		expect(keepalive.mock.calls).toEqual([[1, body(7)]]);
		// From the back and forward cache, where the request of before has failed.
		listeners.get('pageshow')!();
		await vi.advanceTimersByTimeAsync(5000);
		expect(put.mock.calls).toEqual([
			[1, body(7)],
			[1, body(7)]
		]);
		saver.dispose();
	});

	it('still sends the real position that was waiting before the visit', async () => {
		const saver = createProgressSaver(1, { delayMs: 1000 });
		saver.save(body(3));
		startVisit(1, () => {});
		saver.save(body(9));
		await saver.flush();
		expect(put).toHaveBeenCalledTimes(1);
		expect(put).toHaveBeenCalledWith(1, body(3));
		saver.dispose();
	});

	it('saves again once the user reads on', async () => {
		const saver = createProgressSaver(1, { delayMs: 10 });
		startVisit(1, () => {});
		endVisit(1);
		saver.save(body(10));
		await vi.advanceTimersByTimeAsync(20);
		expect(put).toHaveBeenCalledWith(1, body(10));
		saver.dispose();
	});

	it('takes nothing after it is disposed (a late relocation of a closing reader)', async () => {
		const saver = createProgressSaver(1, { delayMs: 10 });
		saver.dispose();
		saver.save(body(9));
		await vi.advanceTimersByTimeAsync(60_000);
		expect(put).not.toHaveBeenCalled();
	});

	it('is per item, keeps the first way back, and goes there while still visiting', () => {
		const first = vi.fn(() => expect(visiting(1)).toBe(true));
		const second = vi.fn();
		startVisit(1, first);
		startVisit(1, second);
		expect(visiting(2)).toBe(false);
		goBack(1);
		expect(first).toHaveBeenCalledTimes(1);
		expect(second).not.toHaveBeenCalled();
		expect(visiting(1)).toBe(false);
		goBack(1); // nothing to do
		expect(first).toHaveBeenCalledTimes(1);
	});
});

describe('a page turn of the user', () => {
	const at = (swiped: number, scrolled: number) => ({ swipedAt: swiped, scrolledAt: scrolled });

	it('is a swipe or a scroll that moved the page', () => {
		expect(userTurned('snap', at(1000, -Infinity), 1200, true)).toBe(true);
		expect(userTurned('scroll', at(-Infinity, 1000), 3000, true)).toBe(true);
	});

	it('is not layout, rotation, settings or a jump', () => {
		for (const reason of ['anchor', 'navigation', 'selection', 'page', null, undefined])
			expect(userTurned(reason, at(1000, 1000), 1100, true)).toBe(false);
	});

	it('is not a tap (snap without a swipe), an old gesture or a page that stayed', () => {
		expect(userTurned('snap', noInput(), 1000, true)).toBe(false);
		expect(userTurned('snap', at(1000, -Infinity), 9000, true)).toBe(false);
		expect(userTurned('scroll', at(-Infinity, 1000), 9000, true)).toBe(false);
		expect(userTurned('snap', at(1000, -Infinity), 1100, false)).toBe(false);
		expect(isSwipe({ x: 0, y: 0 }, { x: 4, y: 3 })).toBe(false);
		expect(isSwipe({ x: 100, y: 0 }, { x: 20, y: 0 })).toBe(true);
	});
});

describe('Just look', () => {
	it('saves nothing through page turns until the place is kept', async () => {
		const saver = createProgressSaver(41, { delayMs: 10 });
		startLook(41);
		// A page turn ends a visit to a clipping, not this.
		endVisit(41);
		goBack(41);
		saver.save(body(2));
		await vi.advanceTimersByTimeAsync(100);
		expect(put).not.toHaveBeenCalled();
		expect(looking(41)).toBe(true);

		keepPlace(41);
		saver.save(body(3));
		await vi.advanceTimersByTimeAsync(100);
		expect(put).toHaveBeenCalledTimes(1);
		saver.dispose();
	});

	it('ends when the book is left, and a clipping visit is not a look', () => {
		startLook(42);
		leaveItem(42);
		expect(visiting(42)).toBe(false);
		startVisit(43, () => {});
		expect(looking(43)).toBe(false);
		leaveItem(43);
	});
});
