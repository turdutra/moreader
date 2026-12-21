import { describe, expect, it } from 'vitest';
import type { SeriesWork } from './api/comics';
import {
	continueLabel,
	entryLabel,
	finishedCount,
	firstUnfinished,
	formatNumber,
	groupSeriesWorks,
	isFinishedWork,
	isReadable,
	isSpecial,
	nextWork,
	parseSeriesFilter,
	readingDirectionLabel,
	seriesCardLabel,
	seriesHref,
	volumeLabel,
	workNumberLabel,
	workPercent
} from './series';

const work = (id: number, extra: Partial<SeriesWork> = {}): SeriesWork => ({
	id,
	title: `Work ${id}`,
	kinds: ['comic'],
	missing: false,
	hidden: false,
	item_id: id * 10,
	...extra
});

describe('numbers', () => {
	it('prints whole numbers plainly and keeps halves', () => {
		expect(formatNumber(2)).toBe('2');
		expect(formatNumber(10.0)).toBe('10');
		expect(formatNumber(2.5)).toBe('2.5');
		expect(formatNumber(0.1 + 0.2)).toBe('0.3');
	});
});

describe('volume and chapter labels', () => {
	it('combines them', () => {
		expect(volumeLabel({ volume_number: 2, chapter_number: 10 })).toBe('Vol. 2 Ch. 10');
		expect(volumeLabel({ volume_number: 2 })).toBe('Vol. 2');
		expect(volumeLabel({ chapter_number: 10.5 })).toBe('Ch. 10.5');
		expect(volumeLabel({ volume_number: 0 })).toBe('Vol. 0');
	});

	it('is null without numbers', () => {
		expect(volumeLabel({})).toBeNull();
		expect(volumeLabel({ volume_number: null, chapter_number: null })).toBeNull();
	});

	it('falls back to the position in the series on a card', () => {
		expect(workNumberLabel({ volume_number: 3 })).toBe('Vol. 3');
		expect(workNumberLabel({ series: { index: 2 } })).toBe('#2');
		expect(workNumberLabel({ series: { index: null } })).toBeNull();
		expect(workNumberLabel({})).toBeNull();
	});

	it('writes the series line of a card', () => {
		expect(
			seriesCardLabel({ series: { name: 'Berserk' }, volume_number: 2, chapter_number: 10 })
		).toBe('Berserk · Vol. 2 Ch. 10');
		expect(seriesCardLabel({ series: { name: 'Dune', index: 2 } })).toBe('Dune #2');
		expect(seriesCardLabel({ series: { name: 'Dune', index: null } })).toBe('Dune');
		expect(seriesCardLabel({ volume_number: 1 })).toBe('Vol. 1');
		expect(seriesCardLabel({})).toBeNull();
	});

	it('calls a work without numbers a special', () => {
		expect(isSpecial({})).toBe(true);
		expect(isSpecial({ volume_number: 1 })).toBe(false);
		expect(entryLabel(work(1))).toBe('Special');
		expect(entryLabel(work(1, { volume_number: 4 }))).toBe('Vol. 4');
	});
});

describe('grouping a series', () => {
	const list = [
		work(1, { volume_number: 1 }),
		work(2, { volume_number: 2, chapter_number: 8 }),
		work(3, { chapter_number: 9 }),
		work(4, { chapter_number: 10 }),
		work(5)
	];

	it('splits volumes, chapters and specials and keeps the order of the server', () => {
		const groups = groupSeriesWorks(list);
		expect(groups.map((g) => g.key)).toEqual(['volumes', 'chapters', 'specials']);
		expect(groups[0].works.map((w) => w.id)).toEqual([1, 2]);
		expect(groups[1].works.map((w) => w.id)).toEqual([3, 4]);
		expect(groups[2].works.map((w) => w.id)).toEqual([5]);
		expect(groups[0].title).toBe('Volumes');
	});

	it('does not reorder inside a group', () => {
		const groups = groupSeriesWorks([work(9, { volume_number: 9 }), work(1, { volume_number: 1 })]);
		expect(groups[0].works.map((w) => w.id)).toEqual([9, 1]);
	});

	it('leaves empty groups out', () => {
		expect(groupSeriesWorks([work(1, { volume_number: 1 })]).map((g) => g.key)).toEqual([
			'volumes'
		]);
		expect(groupSeriesWorks([])).toEqual([]);
	});
});

describe('progress', () => {
	it('reads the percent safely', () => {
		expect(workPercent(work(1, { progress_percent: 42.5 }))).toBe(42.5);
		expect(workPercent(work(1, { progress_percent: 250 }))).toBe(100);
		expect(workPercent(work(1, { progress_percent: -3 }))).toBe(0);
		expect(workPercent(work(1))).toBe(0);
		expect(workPercent(work(1, { progress_percent: NaN }))).toBe(0);
	});

	it('is finished by status or by reaching the end', () => {
		expect(isFinishedWork(work(1, { my_read_status: 'finished' }))).toBe(true);
		expect(isFinishedWork(work(1, { progress_percent: 99 }))).toBe(true);
		expect(isFinishedWork(work(1, { progress_percent: 98.9 }))).toBe(false);
		expect(isFinishedWork(work(1, { my_read_status: 'reading', progress_percent: 10 }))).toBe(
			false
		);
	});

	it('can only open a work with an item that is on disk', () => {
		expect(isReadable(work(1))).toBe(true);
		expect(isReadable(work(1, { missing: true }))).toBe(false);
		expect(isReadable(work(1, { item_id: null }))).toBe(false);
		expect(isReadable({ id: 1, title: 'x', kinds: [], missing: false, hidden: false })).toBe(false);
	});
});

describe('Continue', () => {
	const list = [
		work(1, { volume_number: 1, my_read_status: 'finished' }),
		work(2, { volume_number: 2, progress_percent: 40 }),
		work(3, { volume_number: 3 })
	];

	it('opens the first unfinished work', () => {
		expect(firstUnfinished(list)?.id).toBe(2);
		expect(firstUnfinished([list[0], list[2]])?.id).toBe(3);
	});

	it('skips works that cannot be opened', () => {
		expect(firstUnfinished([work(1, { missing: true }), work(2)])?.id).toBe(2);
	});

	it('is null when everything is read', () => {
		expect(firstUnfinished([list[0]])).toBeNull();
		expect(firstUnfinished([])).toBeNull();
	});

	it('counts the finished works', () => {
		expect(finishedCount(list)).toBe(1);
	});

	it('labels the button', () => {
		expect(continueLabel(list)).toBe('Continue Vol. 2 (40%)');
		expect(continueLabel([list[0], list[2]])).toBe('Continue with Vol. 3');
		expect(continueLabel([list[2]])).toBe('Start Vol. 3');
		expect(continueLabel([list[0]])).toBe('Read again');
		expect(continueLabel([work(7, { title: 'One-shot' })])).toBe('Start Special');
	});
});

describe('the next volume', () => {
	const list = [work(1), work(2, { missing: true }), work(3), work(4)];

	it('is the next one in the list that can be opened', () => {
		expect(nextWork(list, 1)?.id).toBe(3);
		expect(nextWork(list, 3)?.id).toBe(4);
	});

	it('is null at the end or for a work that is not in the series', () => {
		expect(nextWork(list, 4)).toBeNull();
		expect(nextWork(list, 99)).toBeNull();
	});
});

describe('series URLs', () => {
	it('keeps the search and library in the link', () => {
		expect(seriesHref({ q: '', library: null })).toBe('/series');
		expect(seriesHref({ q: ' one piece ', library: 3 })).toBe('/series?q=one+piece&library=3');
	});

	it('reads them back', () => {
		expect(parseSeriesFilter(new URLSearchParams('q=%20x%20&library=4'))).toEqual({
			q: 'x',
			library: 4
		});
		expect(parseSeriesFilter(new URLSearchParams('library=abc'))).toEqual({ q: '', library: null });
		expect(parseSeriesFilter(new URLSearchParams('library=0'))).toEqual({ q: '', library: null });
	});

	it('names the reading directions', () => {
		expect(readingDirectionLabel('rtl')).toContain('Right to left');
		expect(readingDirectionLabel('webtoon')).toContain('Webtoon');
		expect(readingDirectionLabel('ltr')).toBe('Left to right');
		expect(readingDirectionLabel('whatever')).toBe('Left to right');
	});
});
