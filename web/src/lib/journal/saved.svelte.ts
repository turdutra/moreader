// Saving a clipping from a reader or the player: one place makes it and says "Saved to your
// Journal · View" (the toast lives in the root layout).
import {
	createClipping,
	updateClipping,
	type ClippingInfo,
	type CreateClipping,
	type UpdateClipping
} from '../api/journal';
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
 * The server may answer with a clipping it already had; bring that one up to what was asked. With
 * our id it is an earlier try whose answer was lost: what was changed since replaces it. With
 * another id it is the first copy of a highlight: the note is added to its note.
 */
async function settle(made: ClippingInfo, body: CreateClipping): Promise<ClippingInfo> {
	const typed = body.note ?? '';
	const before = made.note ?? '';
	const patch: UpdateClipping = {};
	if (body.id && made.id === body.id) {
		if (before !== typed) patch.note = typed || null;
		if (body.kind === 'moment') {
			if (made.position_s !== body.position_s) patch.position_s = body.position_s;
			if (made.span_s !== body.span_s) patch.span_s = body.span_s;
		}
	} else if (typed && before !== typed && !before.endsWith(`\n${typed}`)) {
		patch.note = before ? `${before}\n${typed}` : typed;
	}
	return Object.keys(patch).length ? updateClipping(made.id, patch) : made;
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
		let made = await createClipping(itemId, body);
		saved.version += 1;
		made = await settle(made, body);
		saved.toast = { id: made.id };
		return made;
	} catch (e) {
		if (onerror) onerror(errorMessage(e));
		else saved.error = errorMessage(e);
		return null;
	} finally {
		timer = setTimeout(dismissToast, TOAST_MS);
	}
}
