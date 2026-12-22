import { describe, expect, it } from 'vitest';
import type { ClippingInfo, JournalEntry } from '../api/journal';
import type { ReadInfo } from '../api/reviews';
import { clippingPlace, momentClipping, pageClipping, readerHref, spotOf } from './clippings';
import {
	WHOLE_PAGE,
	containBox,
	cropStyle,
	isWholePage,
	moveRect,
	pointIn,
	rectFromDrag,
	resizeRect
} from './rect';
import { EARLIER, groupByMonth, monthTitle, monthsOf, readDates, reviewReadId } from './timeline';
import { clippingsHref, journalHref, parseClippingUrl, parseJournalUrl, redirectOld } from './url';

const read = (id: number, extra: Partial<ReadInfo> = {}): ReadInfo => ({
	id,
	work_id: 1,
	status: 'finished',
	created_at: 0,
	updated_at: 0,
	...extra
});

const entry = (id: number, date: string | null): JournalEntry => ({
	read: read(id),
	date,
	work: { id, title: `Book ${id}`, authors: [] },
	has_review: false,
	clippings: 0,
	clipping_previews: [],
	position: 0
});

describe('journal URLs', () => {
	it('reads the deep link and the filters', () => {
		const p = parseJournalUrl(
			new URLSearchParams('read=12&edit=1&year=2025&status=abandoned&review=1&q=%20dune%20')
		);
		expect(p).toEqual({
			year: 2025,
			status: 'abandoned',
			review: true,
			q: 'dune',
			stats: false,
			read: 12,
			book: null,
			edit: true
		});
	});

	it('ignores nonsense', () => {
		const p = parseJournalUrl(new URLSearchParams('read=-1&book=1.5&year=12&status=want&edit=yes'));
		expect(p).toMatchObject({ read: null, book: null, year: null, status: null, edit: false });
	});

	it('writes the address back, leaving out what is not set', () => {
		expect(journalHref()).toBe('/journal');
		expect(journalHref({ read: 3, edit: true })).toBe('/journal?read=3&edit=1');
		expect(journalHref({ book: 9, edit: true })).toBe('/journal?book=9&edit=1');
	});

	it('keeps the meaning of the old history and stats addresses', () => {
		expect(redirectOld('history', new URLSearchParams('year=2024&status=finished'))).toBe(
			'/journal?year=2024&status=finished'
		);
		expect(redirectOld('history', new URLSearchParams('status=reading'))).toBe('/journal');
		expect(redirectOld('stats', new URLSearchParams('year=2023'))).toBe(
			'/journal?year=2023&stats=1'
		);
	});

	it('addresses the clippings of a book and one of them', () => {
		expect(clippingsHref(4)).toBe('/journal/works/4/clippings');
		expect(clippingsHref(4, { kind: 'quote', order: 'book', clipping: 'abc-1' })).toBe(
			'/journal/works/4/clippings?kind=quote&order=book&clipping=abc-1'
		);
		expect(parseClippingUrl(new URLSearchParams('kind=moment&order=book&clipping=x'))).toEqual({
			kind: 'moment',
			order: 'book',
			clipping: 'x',
			scope: null,
			q: ''
		});
		expect(parseClippingUrl(new URLSearchParams('kind=highlight'))).toEqual({
			kind: null,
			order: 'newest',
			clipping: null,
			scope: null,
			q: ''
		});
		expect(clippingsHref(4, { scope: 'series', q: ' wolf ' })).toBe(
			'/journal/works/4/clippings?scope=series&q=wolf'
		);
		expect(parseClippingUrl(new URLSearchParams('scope=book&q=wolf'))).toMatchObject({
			scope: 'book',
			q: 'wolf'
		});
	});
});

describe('timeline', () => {
	it('groups by month, unknown dates under Earlier', () => {
		const groups = groupByMonth([
			entry(1, '2025-03-20'),
			entry(2, '2025-03-01'),
			entry(3, '2024-12-31'),
			entry(4, null)
		]);
		expect(groups.map((g) => [g.key, g.entries.length])).toEqual([
			['2025-03', 2],
			['2024-12', 1],
			[EARLIER, 1]
		]);
		expect(monthTitle(groups[0])).toBe('March 2025');
		expect(monthTitle(groups[2])).toBe('');
	});

	it('shows no day for a month and nothing for an unknown date', () => {
		expect(readDates(read(1, { finished_on: '2024-05-01', date_precision: 'month' }))).toBe(
			'May 2024'
		);
		expect(readDates(read(1, { date_precision: 'unknown' }))).toBe('');
		expect(readDates(read(1, { started_on: '2024-05-02', finished_on: '2024-05-09' }))).toBe(
			'2 May 2024 → 9 May 2024'
		);
	});

	it('opens the newest closed read, else the open one, else none', () => {
		// In the server's order: newest first, undated last.
		const reads = [
			read(5, { status: 'reading', started_on: '2025-01-01' }),
			read(3, { status: 'abandoned', finished_on: '2023-01-01' }),
			read(2, { finished_on: '2020-01-01' }),
			read(1, { date_precision: 'unknown' })
		];
		expect(reviewReadId(reads)).toBe(3);
		expect(reviewReadId([read(5, { status: 'reading' })])).toBe(5);
		expect(reviewReadId([read(6, { status: 'want' })])).toBeNull();
		expect(reviewReadId([])).toBeNull();
	});

	it('offers only months that have begun', () => {
		expect(monthsOf(2025, new Date(2025, 2, 10))).toEqual([1, 2, 3]);
		expect(monthsOf(2024, new Date(2025, 2, 10))).toHaveLength(12);
	});
});

describe('rectangles', () => {
	it('turns a pointer into page fractions, clamped', () => {
		const box = { left: 100, top: 50, width: 200, height: 400 };
		expect(pointIn({ x: 200, y: 250 }, box)).toEqual({ x: 0.5, y: 0.5 });
		expect(pointIn({ x: 0, y: 999 }, box)).toEqual({ x: 0, y: 1 });
	});

	it('builds a rectangle from a drag in any direction and drops a slip', () => {
		expect(rectFromDrag({ x: 0.8, y: 0.6 }, { x: 0.2, y: 0.1 })).toEqual({
			x: 0.2,
			y: 0.1,
			w: 0.6,
			h: 0.5
		});
		expect(rectFromDrag({ x: 0.5, y: 0.5 }, { x: 0.505, y: 0.9 })).toBeNull();
	});

	it('moves and resizes inside the page', () => {
		const rect = { x: 0.5, y: 0.5, w: 0.4, h: 0.4 };
		expect(moveRect(rect, 1, -1)).toEqual({ x: 0.6, y: 0, w: 0.4, h: 0.4 });
		expect(resizeRect(rect, 1, -1)).toEqual({ x: 0.5, y: 0.5, w: 0.5, h: 0.02 });
	});

	it('knows the whole page', () => {
		expect(isWholePage(WHOLE_PAGE)).toBe(true);
		expect(isWholePage({ x: 0, y: 0, w: 1, h: 0.5 })).toBe(false);
		expect(pageClipping(3, WHOLE_PAGE)).toEqual({ kind: 'page', page_index: 3 });
		expect(pageClipping(3, { x: 0, y: 0, w: 1, h: 0.5 }, ' n ')).toEqual({
			kind: 'region',
			page_index: 3,
			rect: { x: 0, y: 0, w: 1, h: 0.5 },
			note: 'n'
		});
	});

	it('finds the drawn part of a letterboxed image', () => {
		expect(containBox({ width: 200, height: 100 }, 100, 100)).toEqual({
			left: 50,
			top: 0,
			width: 100,
			height: 100
		});
	});

	it('crops an image to the rectangle', () => {
		expect(cropStyle({ x: 0.25, y: 0.5, w: 0.5, h: 0.25 }, 800, 1200)).toEqual({
			aspect: 400 / 300,
			width: 200,
			left: -50,
			top: -200
		});
	});
});

describe('clippings', () => {
	const clip = (extra: Partial<ClippingInfo>): ClippingInfo => ({
		id: 'c1',
		work_id: 1,
		item_id: 7,
		kind: 'moment',
		created_at: 0,
		updated_at: 0,
		...extra
	});

	it('saves the last seconds as a moment', () => {
		expect(momentClipping(100, 30)).toEqual({ kind: 'moment', position_s: 70, span_s: 30 });
		expect(momentClipping(5, 30).position_s).toBe(0);
	});

	it('says where a clipping is', () => {
		expect(clippingPlace(clip({ position_s: 70, span_s: 30 }))).toBe('1:10 – 1:40');
		expect(clippingPlace(clip({ kind: 'page', page_index: 0 }))).toContain('1');
	});

	it('opens the reader at the clipping, or nowhere without a file', () => {
		expect(readerHref(clip({}))).toBe('/read/7?clipping=c1');
		expect(readerHref(clip({ item_id: null }))).toBeNull();
		expect(spotOf(clip({ kind: 'page', page_index: 4 }))).toMatchObject({ page: 4, rect: null });
	});
});
