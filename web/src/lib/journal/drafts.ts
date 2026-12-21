// Review drafts: what was typed and not saved yet, one per book and user, kept in the browser so
// that filters, other editors, navigation and a reload do not lose it. Pure (storage is passed in).

/** What a review says; a draft remembers which one it was started from. */
export interface ReviewState {
	/** Half stars, or null. */
	rating: number | null;
	body: string;
}

export interface ReviewDraft extends ReviewState {
	/** The saved review when writing started (null: none). */
	base: ReviewState | null;
	/** "When did you read it?" of a book with no read. */
	remember?: boolean;
	year?: number;
	month?: number;
}

export type Drafts = Record<string, ReviewDraft>;

const key = (userId: number) => `moreader.review-drafts.${userId}`;

export function reviewState(
	review: { rating_half_stars?: number | null; body: string } | null | undefined
): ReviewState | null {
	return review ? { rating: review.rating_half_stars ?? null, body: review.body } : null;
}

/** Do two versions of a review say the same? No review is an empty one. */
export function sameReview(a: ReviewState | null, b: ReviewState | null): boolean {
	return (
		(a?.rating ?? null) === (b?.rating ?? null) && (a?.body ?? '').trim() === (b?.body ?? '').trim()
	);
}

function isState(value: unknown): value is ReviewState {
	const v = value as Partial<ReviewState> | null;
	return (
		typeof v === 'object' &&
		v !== null &&
		typeof v.body === 'string' &&
		(v.rating === null || typeof v.rating === 'number')
	);
}

export function loadDrafts(storage: Storage | null, userId: number): Drafts {
	try {
		const parsed: unknown = JSON.parse(storage?.getItem(key(userId)) ?? '{}');
		if (typeof parsed !== 'object' || parsed === null) return {};
		return Object.fromEntries(
			Object.entries(parsed).filter(
				(e): e is [string, ReviewDraft] =>
					isState(e[1]) &&
					((e[1] as ReviewDraft).base === null || isState((e[1] as ReviewDraft).base))
			)
		);
	} catch {
		return {};
	}
}

export function storeDrafts(storage: Storage | null, userId: number, drafts: Drafts): void {
	try {
		if (Object.keys(drafts).length === 0) storage?.removeItem(key(userId));
		else storage?.setItem(key(userId), JSON.stringify(drafts));
	} catch {
		// full or refused: the draft lives as long as the page
	}
}
