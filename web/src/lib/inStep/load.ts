// What the reader and the player ask when they open: the map and the other format's place. Any
// failure is no offer.
import { getInStep, inStepSupported, type InStep } from '../api/inStep';
import { getProgress, type ProgressInfo } from '../api/progress';
import { session } from '../session.svelte';

/** The map of the pair with this item; null without one, and when it cannot be had. */
export async function loadMap(workId: number, itemId: number): Promise<InStep | null> {
	if (!inStepSupported(session.info)) return null;
	return getInStep(workId, itemId).catch(() => null);
}

/** The saved position in the other format; undefined when it cannot be had. */
export function otherProgress(
	map: InStep,
	itemId: number
): Promise<ProgressInfo | null | undefined> {
	const other = map.ebook_item_id === itemId ? map.audio_item_id : map.ebook_item_id;
	return getProgress(other).catch(() => undefined);
}
