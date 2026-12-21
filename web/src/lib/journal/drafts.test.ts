import { beforeEach, describe, expect, it, vi } from 'vitest';
import { loadDrafts, reviewState, sameReview, storeDrafts, type ReviewDraft } from './drafts';

function memory(): Storage {
	const data = new Map<string, string>();
	return {
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v),
		removeItem: (k: string) => void data.delete(k)
	} as unknown as Storage;
}

const draft: ReviewDraft = { rating: 8, body: 'half written', base: null };

describe('review drafts', () => {
	it('are kept per user', () => {
		const storage = memory();
		storeDrafts(storage, 1, { 7: draft });
		expect(loadDrafts(storage, 1)).toEqual({ 7: draft });
		expect(loadDrafts(storage, 2)).toEqual({});
		storeDrafts(storage, 1, {});
		expect(loadDrafts(storage, 1)).toEqual({});
	});

	it('survive broken or refused storage', () => {
		const storage = memory();
		storage.setItem('moreader.review-drafts.1', '{"7":{"body":1},"8":');
		expect(loadDrafts(storage, 1)).toEqual({});
		storage.setItem('moreader.review-drafts.1', '{"7":{"body":1,"rating":null,"base":null}}');
		expect(loadDrafts(storage, 1)).toEqual({});
		expect(loadDrafts(null, 1)).toEqual({});
		const full = {
			setItem: () => {
				throw new Error('quota');
			}
		} as unknown as Storage;
		expect(() => storeDrafts(full, 1, { 7: draft })).not.toThrow();
	});

	it('compare versions of a review', () => {
		const saved = reviewState({ rating_half_stars: 7, body: 'good' });
		expect(saved).toEqual({ rating: 7, body: 'good' });
		expect(sameReview(saved, { rating: 7, body: 'good ' })).toBe(true);
		expect(sameReview(saved, { rating: 7, body: 'better' })).toBe(false);
		expect(sameReview(saved, null)).toBe(false);
		expect(sameReview(null, { rating: null, body: '' })).toBe(true);
	});
});

describe('the live drafts', () => {
	beforeEach(() => {
		vi.resetModules();
		vi.stubGlobal('localStorage', memory());
	});

	it('come back after a reload, for the same user only', async () => {
		let { session } = await import('../session.svelte');
		let live = await import('./drafts.svelte');
		session.user = { id: 1 } as never;
		live.setDraft(7, draft);
		expect(live.draftOf(7)).toEqual(draft);

		vi.resetModules(); // the page is loaded again
		({ session } = await import('../session.svelte'));
		live = await import('./drafts.svelte');
		session.user = { id: 2 } as never;
		expect(live.draftOf(7)).toBeNull();
		session.user = { id: 1 } as never;
		expect(live.draftOf(7)).toEqual(draft);
		live.setDraft(7, null);
		expect(live.draftOf(7)).toBeNull();
		vi.unstubAllGlobals();
	});
});
