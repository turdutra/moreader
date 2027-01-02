// What the reader and the player ask when they open: the map and the other format's place. Any
// failure is no offer.
import { getInStep, inStepSupported, type InStep } from '../api/inStep';
import { getProgress, type ProgressInfo } from '../api/progress';
import { session } from '../session.svelte';

export interface Other {
	map: InStep;
	/** The saved position in the other format. */
	progress: ProgressInfo | null;
}

export async function loadOther(workId: number, itemId: number): Promise<Other | null> {
	if (!inStepSupported(session.info)) return null;
	try {
		const map = await getInStep(workId, itemId);
		if (!map) return null;
		const other = map.ebook_item_id === itemId ? map.audio_item_id : map.ebook_item_id;
		return { map, progress: await getProgress(other) };
	} catch {
		return null;
	}
}
