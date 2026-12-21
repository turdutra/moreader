// Saving a clipping from a reader or the player: one place makes it and says "Saved to your
// Journal · View" (the toast lives in the root layout).
import { createClipping, type ClippingInfo, type CreateClipping } from '../api/journal';
import { errorMessage } from '../format';

const TOAST_MS = 8000;

export const saved = $state({
	/** The clipping just saved, while the toast shows. */
	toast: null as { id: string } | null,
	error: null as string | null,
	/** Grows with every save or change, for the "N clippings in this book" lists. */
	version: 0
});

let timer: ReturnType<typeof setTimeout> | undefined;

export function dismissToast(): void {
	clearTimeout(timer);
	saved.toast = null;
	saved.error = null;
}

/**
 * Make a clipping and tell the reader. `null` when it did not work: the toast says why, unless
 * `onerror` takes the message (a modal dialog covers the toast).
 */
export async function saveClipping(
	itemId: number,
	body: CreateClipping,
	onerror?: (message: string) => void
): Promise<ClippingInfo | null> {
	dismissToast();
	try {
		const made = await createClipping(itemId, body);
		saved.toast = { id: made.id };
		saved.version += 1;
		return made;
	} catch (e) {
		if (onerror) onerror(errorMessage(e));
		else saved.error = errorMessage(e);
		return null;
	} finally {
		timer = setTimeout(dismissToast, TOAST_MS);
	}
}
