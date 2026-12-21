// "Visiting" a place (ADR 0023): a clipping was opened or a moment played. Looking must not move
// the saved position, so while an item is being visited nothing saves it (progressSaver.ts asks
// here, and every reader and the player save through it). A visit ends when the user turns a page,
// says "Continue from here" (audio), goes back to where they were, or leaves the reader.
import { SvelteMap } from 'svelte/reactivity';

/** Item id -> how to get back to where the user was. */
const visits = new SvelteMap<number, () => void>();

/** Start visiting. A second jump during a visit keeps the first way back (the real place). */
export function startVisit(itemId: number, back: () => void): void {
	if (!visits.has(itemId)) visits.set(itemId, back);
}

export function visiting(itemId: number | null): boolean {
	return itemId !== null && visits.has(itemId);
}

export function endVisit(itemId: number | null): void {
	if (itemId !== null) visits.delete(itemId);
}

/** "Back to where I was": move there (still visiting, so nothing is saved), then end the visit. */
export function goBack(itemId: number | null): void {
	if (itemId === null) return;
	visits.get(itemId)?.();
	visits.delete(itemId);
}
