// What is selected in the Library (ADR 0028): works in the Books view, series in the Series view.
// It stays while the search and the filters change; the page ends it on leaving the view.
import { SvelteMap, SvelteSet } from 'svelte/reactivity';

/** The most that can be selected. */
export const MAX_SELECTED = 10_000;

export class Selection {
	/** Selected ids, in the order they were selected. */
	readonly ids = new SvelteSet<number>();
	/** "Select" was chosen: the tick boxes show with nothing selected too. */
	started = $state(false);
	/** Whether each work seen in a list is hidden, to offer "Unhide". */
	readonly #hidden = new SvelteMap<number, boolean>();
	/** The last one ticked, where a shift-click range starts. */
	#anchor: number | null = null;
	/** Another number after every `clear` and `stop`: what was asked for before is void. */
	epoch = 0;

	get active(): boolean {
		return this.started || this.ids.size > 0;
	}

	/** Add these; false if the limit left some out. */
	add(ids: Iterable<number>): boolean {
		for (const id of ids) {
			if (this.ids.has(id)) continue;
			if (this.ids.size >= MAX_SELECTED) return false;
			this.ids.add(id);
		}
		return true;
	}

	/**
	 * Tick or untick one. With `range` (the ids as the list shows them, on a shift-click),
	 * everything between it and the one ticked before goes the same way.
	 */
	pick(id: number, on: boolean, range?: readonly number[]): boolean {
		let ids = [id];
		const from = range && this.#anchor !== null ? range.indexOf(this.#anchor) : -1;
		const to = range?.indexOf(id) ?? -1;
		if (range && from >= 0 && to >= 0)
			ids = range.slice(Math.min(from, to), Math.max(from, to) + 1);
		this.#anchor = id;
		if (on) return this.add(ids);
		for (const one of ids) this.ids.delete(one);
		return true;
	}

	remove(ids: Iterable<number>): void {
		for (const id of ids) this.ids.delete(id);
	}

	/** Empty it, and stay in "Select". */
	clear(): void {
		this.epoch += 1;
		this.started = true;
		this.ids.clear();
		this.#anchor = null;
	}

	stop(): void {
		this.epoch += 1;
		this.started = false;
		this.ids.clear();
		this.#anchor = null;
	}

	/** Remember which of these works are hidden. */
	seen(works: readonly { id: number; hidden?: boolean }[]): void {
		for (const work of works) this.#hidden.set(work.id, work.hidden === true);
	}

	/**
	 * May a selected work be hidden? `showHidden`: hidden works are listed, so one that was
	 * never seen (selected by "Select all") may be.
	 */
	mayHaveHidden(showHidden: boolean): boolean {
		for (const id of this.ids) {
			const hidden = this.#hidden.get(id);
			if (hidden === true || (hidden === undefined && showHidden)) return true;
		}
		return false;
	}
}
