// Reordering a reading list (an `ordered` folder): move one work up, down or to a place, and say
// what changed. Pure and tested; the page sends the resulting ids with `PUT .../order`.
import { t } from '../i18n/index.svelte';

/** A copy of `ids` with the entry at `from` moved to index `to` (both clamped to the list). */
export function moveItem<T>(items: readonly T[], from: number, to: number): T[] {
	const copy = [...items];
	if (copy.length === 0 || from < 0 || from >= copy.length) return copy;
	const target = Math.min(Math.max(0, to), copy.length - 1);
	const [moved] = copy.splice(from, 1);
	copy.splice(target, 0, moved);
	return copy;
}

export const moveUp = <T>(items: readonly T[], index: number): T[] =>
	moveItem(items, index, index - 1);

export const moveDown = <T>(items: readonly T[], index: number): T[] =>
	moveItem(items, index, index + 1);

/** Can the entry at `index` go up (`-1`) or down (`1`)? */
export function canMoveBy(length: number, index: number, direction: -1 | 1): boolean {
	const to = index + direction;
	return index >= 0 && index < length && to >= 0 && to < length;
}

/** Same ids in the same order? (Nothing to save when it is.) */
export function sameOrder(a: readonly number[], b: readonly number[]): boolean {
	return a.length === b.length && a.every((id, i) => id === b[i]);
}

/** What a screen reader hears after a move: "Dune moved to position 2 of 5". */
export function moveAnnouncement(title: string, index: number, length: number): string {
	return t('web.shelfOrder.moved', { title, position: index + 1, total: length });
}
