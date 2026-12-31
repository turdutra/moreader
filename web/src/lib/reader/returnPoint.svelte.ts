// The way back after a jump. Going to a chapter, following a link or dragging the slider counts as
// reading there (the place is saved), but the place the reader came from is kept, also after turning
// pages, until they go back or leave the book. Looking at a clipping is something else: that does
// not move the saved place at all (visit.svelte.ts).

export class ReturnPoint<T> {
	/** Where "Back to where I was" leads. */
	place = $state.raw<T | null>(null);
	/** No page was turned since the jump: the reader may still be looking for the place. */
	fresh = $state(false);

	/**
	 * The reader jumped away from `from`. Jumping again without reading there (another try with the
	 * slider) keeps the first place: that is where they were.
	 */
	jumped(from: T): void {
		if (this.place === null || !this.fresh) this.place = from;
		this.fresh = true;
	}

	/** A page was turned: they read on where they are. */
	turned(): void {
		this.fresh = false;
	}

	/** Going back: the place, which is then used up. */
	take(): T | null {
		const place = this.place;
		this.clear();
		return place;
	}

	clear(): void {
		this.place = null;
		this.fresh = false;
	}
}
