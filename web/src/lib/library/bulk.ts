// Requests about many books (ADR 0028). The server takes 500 ids at a time, so longer lists go
// in chunks, one after another. Pure apart from the calls it is given; tested.
import { ApiError } from '../api/client';

export const CHUNK = 500;
/** More unknown ids than this are no coincidence (the folder itself may be gone): then it fails. */
export const MAX_GONE = 20;

export interface ChunkResult<T> {
	/** The answer of each request that worked. */
	results: T[];
	/** The ids dealt with, `gone` included: the first ones of the list. */
	done: number[];
	/** Books or series the server does not have (any more): left out. */
	gone: number[];
	/** Why it stopped before the end (nothing after that was sent). */
	error?: unknown;
}

/**
 * The server refuses a whole request with 404 when one id in it is unknown (merged or removed
 * since it was selected). Such a chunk is halved until the unknown ones are found, and the rest
 * goes through.
 */
export async function inChunks<T>(
	ids: readonly number[],
	send: (chunk: number[]) => Promise<T>
): Promise<ChunkResult<T>> {
	const results: T[] = [];
	const done: number[] = [];
	const gone: number[] = [];
	let refusal: unknown;

	async function deal(chunk: number[]): Promise<void> {
		try {
			results.push(await send(chunk));
			done.push(...chunk);
		} catch (error) {
			const unknown = error instanceof ApiError && error.status === 404;
			if (!unknown || ids.length === 1 || gone.length >= MAX_GONE) throw error;
			if (chunk.length === 1) {
				refusal = error;
				gone.push(...chunk);
				done.push(...chunk);
				return;
			}
			const half = Math.ceil(chunk.length / 2);
			await deal(chunk.slice(0, half));
			await deal(chunk.slice(half));
		}
	}

	try {
		for (let at = 0; at < ids.length; at += CHUNK) await deal(ids.slice(at, at + CHUNK));
	} catch (error) {
		return { results, done, gone, error };
	}
	// Not one of them is known: the server's answer says more than "nothing done".
	if (ids.length > 0 && gone.length === ids.length)
		return { results, done: [], gone, error: refusal };
	return { results, done, gone };
}
