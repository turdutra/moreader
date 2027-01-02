import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SaveQueue, type SaveOutcome } from './saveQueue';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

function setup(
	options: {
		results?: (SaveOutcome | Error)[];
		delayMs?: number;
		maxWaitMs?: number;
		retryDelaysMs?: number[];
	} = {}
) {
	const sent: number[] = [];
	const results = [...(options.results ?? [])];
	const onStale = vi.fn();
	const onError = vi.fn();
	const queue = new SaveQueue<number>({
		delayMs: options.delayMs ?? 1000,
		maxWaitMs: options.maxWaitMs ?? 5000,
		retryDelaysMs: options.retryDelaysMs ?? [2000, 4000],
		onStale,
		onError,
		async save(value) {
			sent.push(value);
			const next = results.shift() ?? 'saved';
			if (next instanceof Error) throw next;
			return next;
		}
	});
	return { queue, sent, onStale, onError };
}

describe('SaveQueue', () => {
	it('sends the latest value once the changes stop', async () => {
		const { queue, sent } = setup();
		queue.schedule(1);
		await vi.advanceTimersByTimeAsync(600);
		queue.schedule(2);
		await vi.advanceTimersByTimeAsync(600);
		expect(sent).toEqual([]);
		queue.schedule(3);
		await vi.advanceTimersByTimeAsync(1000);
		expect(sent).toEqual([3]);
		expect(queue.pending).toBeUndefined();
	});

	it('does not wait longer than maxWaitMs when the changes never stop', async () => {
		const { queue, sent } = setup({ delayMs: 1000, maxWaitMs: 3000 });
		for (let i = 1; i <= 8; i += 1) {
			queue.schedule(i);
			await vi.advanceTimersByTimeAsync(500);
		}
		// 4 seconds in: one send happened by the 3 s mark, with the value of that moment.
		expect(sent.length).toBe(1);
		expect(sent[0]).toBeGreaterThanOrEqual(6);
	});

	it('flush sends at once and does nothing when empty', async () => {
		const { queue, sent } = setup();
		await queue.flush();
		expect(sent).toEqual([]);
		queue.schedule(7);
		await queue.flush();
		expect(sent).toEqual([7]);
		await vi.advanceTimersByTimeAsync(10_000);
		expect(sent).toEqual([7]);
	});

	it('retries a failed send with growing waits and keeps the latest value', async () => {
		const { queue, sent, onError } = setup({
			results: [new Error('offline'), new Error('offline'), 'saved']
		});
		queue.schedule(1);
		await vi.advanceTimersByTimeAsync(1000);
		expect(sent).toEqual([1]);
		expect(onError).toHaveBeenCalledTimes(1);
		queue.schedule(2); // replaces the waiting value, does not shorten the wait
		await vi.advanceTimersByTimeAsync(1999);
		expect(sent).toEqual([1]);
		await vi.advanceTimersByTimeAsync(1);
		expect(sent).toEqual([1, 2]);
		await vi.advanceTimersByTimeAsync(3999);
		expect(sent).toEqual([1, 2]);
		await vi.advanceTimersByTimeAsync(1);
		expect(sent).toEqual([1, 2, 2]);
		expect(queue.pending).toBeUndefined();
		await vi.advanceTimersByTimeAsync(60_000);
		expect(sent).toEqual([1, 2, 2]);
	});

	it('retryNow skips the wait (the browser is online again)', async () => {
		const { queue, sent } = setup({ results: [new Error('offline')] });
		queue.schedule(1);
		await vi.advanceTimersByTimeAsync(1000);
		expect(sent).toEqual([1]);
		queue.retryNow();
		await vi.advanceTimersByTimeAsync(0);
		expect(sent).toEqual([1, 1]);
	});

	it('drops a stale value instead of retrying it', async () => {
		const { queue, sent, onStale } = setup({ results: ['stale'] });
		queue.schedule(5);
		await vi.advanceTimersByTimeAsync(1000);
		expect(onStale).toHaveBeenCalledWith(5);
		await vi.advanceTimersByTimeAsync(60_000);
		expect(sent).toEqual([5]);
		// The next change is sent normally.
		queue.schedule(6);
		await vi.advanceTimersByTimeAsync(1000);
		expect(sent).toEqual([5, 6]);
	});

	it('sends a change that arrives while a send is in flight afterwards', async () => {
		let release: () => void = () => undefined;
		const sent: number[] = [];
		const queue = new SaveQueue<number>({
			delayMs: 100,
			maxWaitMs: 1000,
			save: (v) => {
				sent.push(v);
				return new Promise<'saved'>((resolve) => {
					release = () => resolve('saved');
				});
			}
		});
		queue.schedule(1);
		await vi.advanceTimersByTimeAsync(100);
		expect(sent).toEqual([1]);
		queue.schedule(2);
		await vi.advanceTimersByTimeAsync(500);
		expect(sent).toEqual([1]); // only one send at a time
		release();
		await vi.advanceTimersByTimeAsync(100);
		expect(sent).toEqual([1, 2]);
		release();
	});

	it('says what may not have arrived when the page closes: waiting, or on its way', async () => {
		let arrive = () => {};
		const queue = new SaveQueue<number>({
			delayMs: 1000,
			maxWaitMs: 5000,
			save: () => new Promise((done) => (arrive = () => done('saved')))
		});
		expect(queue.unsent).toBeUndefined();
		queue.schedule(9);
		expect(queue.unsent).toBe(9);
		await vi.advanceTimersByTimeAsync(1000);
		expect(queue.pending).toBeUndefined();
		expect(queue.unsent).toBe(9);
		queue.schedule(10);
		expect(queue.unsent).toBe(10);
		arrive();
		await vi.advanceTimersByTimeAsync(1000);
		arrive();
		await vi.advanceTimersByTimeAsync(0);
		expect(queue.unsent).toBeUndefined();
	});

	it('does nothing after dispose', async () => {
		const { queue, sent } = setup();
		queue.schedule(1);
		queue.dispose();
		queue.schedule(2);
		await vi.advanceTimersByTimeAsync(10_000);
		expect(sent).toEqual([]);
	});
});
