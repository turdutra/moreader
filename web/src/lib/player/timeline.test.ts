import { describe, expect, it } from 'vitest';
import {
	buildTimeline,
	chapterEnd,
	chapterIndexAt,
	clampPosition,
	currentSectionEnd,
	locate,
	resumePosition,
	skip,
	toChapters,
	tracksAsChapters,
	toPosition,
	withDuration
} from './timeline';

const three = buildTimeline([
	{ id: 10, duration_s: 100 },
	{ id: 11, duration_s: 50 },
	{ id: 12, duration_s: 200 }
]);

describe('buildTimeline', () => {
	it('lays the tracks end to end', () => {
		expect(three.offsets).toEqual([0, 100, 150]);
		expect(three.total).toBe(350);
		expect(three.ids).toEqual([10, 11, 12]);
	});
	it('treats a missing length as zero', () => {
		const t = buildTimeline([
			{ id: 1, duration_s: null },
			{ id: 2, duration_s: 30 },
			{ id: 3, duration_s: Number.NaN }
		]);
		expect(t.durations).toEqual([0, 30, 0]);
		expect(t.total).toBe(30);
	});
});

describe('locate', () => {
	it('finds the track and the offset inside it', () => {
		expect(locate(three, 0)).toEqual({ index: 0, offset: 0 });
		expect(locate(three, 99.5)).toEqual({ index: 0, offset: 99.5 });
		expect(locate(three, 120)).toEqual({ index: 1, offset: 20 });
		expect(locate(three, 349)).toEqual({ index: 2, offset: 199 });
	});
	it('puts a boundary in the next track', () => {
		expect(locate(three, 100)).toEqual({ index: 1, offset: 0 });
		expect(locate(three, 150)).toEqual({ index: 2, offset: 0 });
	});
	it('puts the end (and beyond) at the end of the last track', () => {
		expect(locate(three, 350)).toEqual({ index: 2, offset: 200 });
		expect(locate(three, 9999)).toEqual({ index: 2, offset: 200 });
		expect(locate(three, -5)).toEqual({ index: 0, offset: 0 });
	});
	it('skips tracks of unknown length', () => {
		const t = buildTimeline([
			{ id: 1, duration_s: 60 },
			{ id: 2, duration_s: null },
			{ id: 3, duration_s: 60 }
		]);
		expect(locate(t, 60)).toEqual({ index: 2, offset: 0 });
		expect(locate(t, 120)).toEqual({ index: 2, offset: 60 });
	});
	it('works when no length is known', () => {
		const t = buildTimeline([{ id: 1, duration_s: null }]);
		expect(locate(t, 30)).toEqual({ index: 0, offset: 30 });
		expect(locate(buildTimeline([]), 5)).toEqual({ index: 0, offset: 0 });
	});
});

describe('positions', () => {
	it('converts a track offset back to the timeline', () => {
		expect(toPosition(three, 1, 20)).toBe(120);
		expect(toPosition(three, 2, 0)).toBe(150);
		expect(toPosition(three, 1, 500)).toBe(150); // not past the end of its track
		expect(toPosition(three, 9, 3)).toBe(3);
	});
	it('round-trips with locate', () => {
		for (const p of [0, 1, 99, 100, 123.4, 300, 349.9]) {
			const { index, offset } = locate(three, p);
			expect(toPosition(three, index, offset)).toBeCloseTo(p);
		}
	});
	it('skips back and forth across tracks and stays inside the book', () => {
		expect(skip(three, 95, 30)).toBe(125);
		expect(skip(three, 5, -15)).toBe(0);
		expect(skip(three, 340, 30)).toBe(350);
		expect(clampPosition(three, Number.NaN)).toBe(0);
	});
	it('learns the real length of a track', () => {
		const t = buildTimeline([
			{ id: 1, duration_s: null },
			{ id: 2, duration_s: 30 }
		]);
		const learned = withDuration(t, 0, 45);
		expect(learned.offsets).toEqual([0, 45]);
		expect(learned.total).toBe(75);
		expect(withDuration(t, 0, 0)).toBe(t);
		expect(withDuration(t, 5, 10)).toBe(t);
	});
});

describe('chapters', () => {
	const chapters = toChapters(
		[
			{ title: 'Two', start_s: 120 },
			{ title: 'One', start_s: 0 },
			{ title: 'Bad', start_s: null },
			{ title: 'Beyond', start_s: 900 }
		],
		350
	);
	it('keeps the usable ones in order', () => {
		expect(chapters.map((c) => c.title)).toEqual(['One', 'Two']);
	});
	it('finds the chapter at a position', () => {
		expect(chapterIndexAt(chapters, 0)).toBe(0);
		expect(chapterIndexAt(chapters, 119.9)).toBe(0);
		expect(chapterIndexAt(chapters, 120)).toBe(1);
		expect(chapterIndexAt(chapters, 349)).toBe(1);
		expect(chapterIndexAt([], 5)).toBe(-1);
		expect(chapterIndexAt([{ title: 'x', start_s: 10 }], 5)).toBe(-1);
	});
	it('knows where a chapter ends', () => {
		expect(chapterEnd(chapters, 0, 350)).toBe(120);
		expect(chapterEnd(chapters, 1, 350)).toBe(350);
	});
	it('ends the section at the chapter, or at the file when there are no chapters', () => {
		expect(currentSectionEnd(three, chapters, 50)).toBe(120);
		expect(currentSectionEnd(three, [], 120)).toBe(150);
		expect(currentSectionEnd(three, [], 10)).toBe(100);
	});
});

describe('tracksAsChapters', () => {
	it('makes each file of a known length a chapter', () => {
		expect(tracksAsChapters(three, ['One', '', 'Three'])).toEqual([
			{ title: 'One', start_s: 0 },
			{ title: 'Part 2', start_s: 100 },
			{ title: 'Three', start_s: 150 }
		]);
		const odd = buildTimeline([
			{ id: 1, duration_s: null },
			{ id: 2, duration_s: 30 }
		]);
		expect(tracksAsChapters(odd, ['a', 'b'])).toEqual([{ title: 'b', start_s: 0 }]);
	});
});

describe('resumePosition', () => {
	it('resumes where the server says', () => {
		expect(resumePosition(three, { position_s: 123, percent: 35 })).toBe(123);
	});
	it('starts over when there is nothing, it was finished, or it is nonsense', () => {
		expect(resumePosition(three, null)).toBe(0);
		expect(resumePosition(three, { position_s: null, percent: 5 })).toBe(0);
		expect(resumePosition(three, { position_s: 349, percent: 99.7 })).toBe(0);
		expect(resumePosition(three, { position_s: 349.5, percent: 50 })).toBe(0);
		expect(resumePosition(three, { position_s: -10, percent: 5 })).toBe(0);
	});
});
