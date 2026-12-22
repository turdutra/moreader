// A clipping's note being written and not saved: kept while the app runs, so that another kind
// filter, "Open in book" or another page does not drop it. Per user.

export interface NoteDraft {
	text: string;
	/** The saved note writing started from. */
	base: string;
}

const drafts = new Map<string, NoteDraft>();

const key = (userId: number | undefined, clippingId: string) => `${userId ?? ''}:${clippingId}`;

export function noteDraft(userId: number | undefined, clippingId: string): NoteDraft | null {
	return drafts.get(key(userId, clippingId)) ?? null;
}

export function setNoteDraft(
	userId: number | undefined,
	clippingId: string,
	draft: NoteDraft | null
): void {
	if (draft) drafts.set(key(userId, clippingId), draft);
	else drafts.delete(key(userId, clippingId));
}
