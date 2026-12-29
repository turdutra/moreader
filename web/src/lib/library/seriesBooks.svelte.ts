// Which books the series cards stand for, under the search and filter in force (ADR 0034). Asked
// for only while selecting; forgotten when the list changes.
import { SvelteMap } from 'svelte/reactivity';
import type { LibraryEntry } from '../api/library';
import { booksBySeries } from './entries';

export class SeriesBooks {
	readonly #books = new SvelteMap<number, number[]>();
	/** The ids of everything that matches, read once for all cards. */
	#all: Promise<number[]> | null = null;
	#generation = 0;

	get(seriesId: number): number[] | undefined {
		return this.#books.get(seriesId);
	}

	clear(): void {
		this.#generation += 1;
		this.#all = null;
		this.#books.clear();
	}

	/** The books of one series, from `load` unless known. */
	async of(seriesId: number, load: () => Promise<number[]>): Promise<number[]> {
		const known = this.#books.get(seriesId);
		if (known) return known;
		const generation = this.#generation;
		const ids = await load();
		if (generation === this.#generation) this.#books.set(seriesId, ids);
		return ids;
	}

	/** Find out what the series cards on screen stand for, with one request for all of them. */
	async learn(entries: readonly LibraryEntry[], loadAll: () => Promise<number[]>): Promise<void> {
		const generation = this.#generation;
		const asked = (this.#all ??= loadAll());
		let ids: number[];
		try {
			ids = await asked;
		} catch {
			// Each card can still be asked about when it is ticked.
			if (this.#all === asked) this.#all = null;
			return;
		}
		if (generation !== this.#generation) return;
		for (const [series, books] of booksBySeries(entries, ids))
			if (!this.#books.has(series)) this.#books.set(series, books);
	}
}
