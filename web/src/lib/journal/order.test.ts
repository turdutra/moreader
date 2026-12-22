import { describe, expect, it } from 'vitest';
import type { ClippingInfo } from '../api/journal';
import { orderClippings } from './order';

const clip = (id: string, patch: Partial<ClippingInfo>) =>
	({
		id,
		kind: 'page',
		item_id: 1,
		work_id: 1,
		created_at: 0,
		updated_at: 0,
		...patch
	}) as ClippingInfo;

describe('the order of a book’s clippings', () => {
	const list = [
		clip('late', { page_index: 9, created_at: 1 }),
		clip('early', { page_index: 1, created_at: 2 }),
		clip('audio', { item_id: 2, position_s: 5, created_at: 3 })
	];
	const ids = (l: ClippingInfo[]) => l.map((c) => c.id);

	it('newest first', () => {
		expect(ids(orderClippings(list, 'newest'))).toEqual(['audio', 'early', 'late']);
	});

	it('as in the book, one format after the other', () => {
		expect(ids(orderClippings(list, 'book'))).toEqual(['early', 'late', 'audio']);
	});
});
