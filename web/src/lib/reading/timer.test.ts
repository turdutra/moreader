import { afterEach, describe, expect, it, vi } from 'vitest';

const sent = vi.hoisted(() => [] as { seconds: number }[]);
vi.mock('../api/progress', () => ({
	addReading: async (_item: number, body: { seconds: number }) => void sent.push(body),
	addReadingKeepalive: () => {}
}));

import { createReadingTimer } from './timer';

describe('reading time while the audiobook of the book plays', () => {
	afterEach(() => vi.useRealTimers());

	it('is not counted: the player counts it as listening', async () => {
		vi.useFakeTimers();
		const timer = createReadingTimer(1, 'epub');
		timer.page({ id: 'a', words: 100 }, false);
		vi.advanceTimersByTime(10_000);
		timer.listening(true);
		timer.page({ id: 'b', words: 100 }, true);
		vi.advanceTimersByTime(60_000);
		timer.listening(false);
		timer.dispose();
		await vi.advanceTimersByTimeAsync(0);
		expect(sent.reduce((sum, c) => sum + c.seconds, 0)).toBe(10);
	});
});
