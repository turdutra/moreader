import { describe, expect, it, vi } from 'vitest';
import { CHUNK, inChunks } from './bulk';

const ids = Array.from({ length: CHUNK * 2 + 1 }, (_, i) => i + 1);

describe('inChunks', () => {
	it('sends at most 500 at a time, one after another', async () => {
		const running: number[] = [];
		let most = 0;
		const send = vi.fn(async (chunk: number[]) => {
			running.push(1);
			most = Math.max(most, running.length);
			await Promise.resolve();
			running.pop();
			return chunk.length;
		});
		const done = await inChunks(ids, send);
		expect(done.results).toEqual([500, 500, 1]);
		expect(done.done).toEqual(ids);
		expect(done.error).toBeUndefined();
		expect(most).toBe(1);
	});

	it('stops at a failing chunk and says what was done', async () => {
		const boom = new Error('boom');
		const send = vi.fn(async (chunk: number[]) => {
			if (chunk[0] > CHUNK) throw boom;
			return chunk;
		});
		const done = await inChunks(ids, send);
		expect(send).toHaveBeenCalledTimes(2);
		expect(done.done).toEqual(ids.slice(0, CHUNK));
		expect(done.results).toEqual([ids.slice(0, CHUNK)]);
		expect(done.error).toBe(boom);
	});
});
