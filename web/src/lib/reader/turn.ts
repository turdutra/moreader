// Did the user turn the page with their own hand? The ebook engine reports every relocation, also
// those of layout, rotation, settings and jumps; only a swipe or a scroll of the user counts.
// Pure.

/** A finger has to travel this far for a touch to be a swipe and not a tap. */
export const SWIPE_PX = 30;
const SWIPE_MS = 1500;
/** Longer: a flung page keeps scrolling after the finger is gone. */
const SCROLL_MS = 3000;

export interface UserInput {
	/** When the user last swiped, and last scrolled (wheel, finger or scrollbar); ms. */
	swipedAt: number;
	scrolledAt: number;
}

export const noInput = (): UserInput => ({ swipedAt: -Infinity, scrolledAt: -Infinity });

export function isSwipe(from: { x: number; y: number }, to: { x: number; y: number }): boolean {
	return Math.max(Math.abs(to.x - from.x), Math.abs(to.y - from.y)) > SWIPE_PX;
}

/**
 * `reason` is foliate's: `snap` after a touch (also after a mere tap), `scroll` in the scrolled
 * layout, `anchor`, `navigation` and `selection` for moves of its own. `moved`: the place changed.
 */
export function userTurned(
	reason: unknown,
	input: UserInput,
	now: number,
	moved: boolean
): boolean {
	if (!moved) return false;
	if (reason === 'snap') return now - input.swipedAt < SWIPE_MS;
	if (reason === 'scroll') return now - input.scrolledAt < SCROLL_MS;
	return false;
}
