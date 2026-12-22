import { describe, expect, it, vi } from 'vitest';
import { ApiError } from '../api/client';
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

	it('leaves out ids the server does not have any more', async () => {
		const unknown = [3, 700];
		const sent: number[] = [];
		const done = await inChunks(ids, async (chunk) => {
			if (chunk.some((id) => unknown.includes(id))) throw new ApiError(404, 'not_found', 'No');
			sent.push(...chunk);
			return chunk.length;
		});
		expect(done.error).toBeUndefined();
		expect(done.gone).toEqual(unknown);
		expect(done.done).toEqual(ids);
		expect(sent).toEqual(ids.filter((id) => !unknown.includes(id)));
	});

	it('gives up when everything is unknown, as with a folder that is gone', async () => {
		const send = vi.fn(async () => {
			throw new ApiError(404, 'not_found', 'No such folder');
		});
		const done = await inChunks(ids, send);
		expect(done.error).toBeInstanceOf(ApiError);
		expect(send.mock.calls.length).toBeLessThan(80);
		expect((await inChunks([1, 2], send)).error).toBeInstanceOf(ApiError);
		expect((await inChunks([1], send)).error).toBeInstanceOf(ApiError);
	});
});
