// The page lists of comics that are asked for before the reader is there: of the next volume while
// this one is ending, and of a comic while its reader is still being loaded.
import { getPages, type ComicPage } from '../api/comics';

/** The page list of a volume got ready before it is opened; each is asked for once, and handed over once. */
export class NextVolume<T> {
	readonly #asked = new Set<number>();
	readonly #ready = new Map<number, T>();

	async prepare(itemId: number, may: boolean, list: () => Promise<T>): Promise<T | null> {
		if (!may || this.#asked.has(itemId)) return null;
		this.#asked.add(itemId);
		try {
			const got = await list();
			this.#ready.set(itemId, got);
			return got;
		} catch {
			this.#asked.delete(itemId);
			return null;
		}
	}

	take(itemId: number): T | null {
		const got = this.#ready.get(itemId) ?? null;
		this.#ready.delete(itemId);
		return got;
	}
}

const nextVolume = new NextVolume<ComicPage[]>();

/** Get the next volume's list ready; null when it is there already, or may not be fetched. */
export const preparePages = (itemId: number, may: boolean): Promise<ComicPage[] | null> =>
	nextVolume.prepare(itemId, may, () => getPages(itemId));

/** The pages of a comic that is being opened. */
export async function openPages(itemId: number): Promise<ComicPage[]> {
	return nextVolume.take(itemId) ?? getPages(itemId);
}
