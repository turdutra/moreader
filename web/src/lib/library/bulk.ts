// Requests about many books (ADR 0028). The server takes 500 ids at a time, so longer lists go
// in chunks, one after another. Pure apart from the calls it is given; tested.

export const CHUNK = 500;

export interface ChunkResult<T> {
	/** The answer of each chunk that worked. */
	results: T[];
	/** The ids of those chunks. */
	done: number[];
	/** Why it stopped before the end (nothing after that chunk was sent). */
	error?: unknown;
}

export async function inChunks<T>(
	ids: readonly number[],
	send: (chunk: number[]) => Promise<T>
): Promise<ChunkResult<T>> {
	const results: T[] = [];
	for (let at = 0; at < ids.length; at += CHUNK) {
		try {
			results.push(await send(ids.slice(at, at + CHUNK)));
		} catch (error) {
			return { results, done: ids.slice(0, at), error };
		}
	}
	return { results, done: [...ids] };
}
