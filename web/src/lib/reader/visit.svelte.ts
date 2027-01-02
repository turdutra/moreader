// Looking without moving the saved place. While an item is visited nothing saves it
// (progressSaver.ts asks here, and every reader and the player save through it) and no time is
// counted (reading/timer.ts). There are two kinds of visit:
// - to a clipping or a moment (ADR 0023): it ends when the user turns a page, says "Continue from
//   here" (audio), goes back to where they were, or leaves the reader;
// - "Just look" (ADR 0039 slice 7): the whole book is opened this way. Turning pages does not end
//   it, only "Keep this place" or leaving the book.
import { SvelteMap } from 'svelte/reactivity';

/** Item id -> how to get back to where the user was; `null` for "Just look". */
const visits = new SvelteMap<number, (() => void) | null>();

/** Start visiting. A second jump during a visit keeps the first way back (the real place). */
export function startVisit(itemId: number, back: () => void): void {
	if (!visits.has(itemId)) visits.set(itemId, back);
}

/** Open the item with "Just look". */
export function startLook(itemId: number): void {
	visits.set(itemId, null);
}

export function visiting(itemId: number | null): boolean {
	return itemId !== null && visits.has(itemId);
}

/** Is the item open with "Just look"? */
export function looking(itemId: number | null): boolean {
	return itemId !== null && visits.get(itemId) === null;
}

/** End a visit to a clipping; "Just look" goes on. */
export function endVisit(itemId: number | null): void {
	if (itemId !== null && !looking(itemId)) visits.delete(itemId);
}

/** "Keep this place": "Just look" becomes reading. The caller saves the place. */
export function keepPlace(itemId: number | null): void {
	if (itemId !== null) visits.delete(itemId);
}

/** The reader or the player left the item: any visit is over. */
export function leaveItem(itemId: number | null): void {
	if (itemId !== null) visits.delete(itemId);
}

/** "Back to where I was": move there (still visiting, so nothing is saved), then end the visit. */
export function goBack(itemId: number | null): void {
	if (itemId === null) return;
	const back = visits.get(itemId);
	if (!back) return;
	back();
	visits.delete(itemId);
}
