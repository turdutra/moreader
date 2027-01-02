import { describe, expect, it } from 'vitest';
import { Follower, firstFromPage, sentenceAt, voiceOffset, type TimedSentence } from './follower';
import type { Span } from './text';

const s = (start: number, end: number, offset: number, length = 100): TimedSentence => ({
	start,
	end,
	offset,
	length,
	text: `at ${offset}`
});

// Two chapters, pages of 150 characters: a sentence of chapter 0 crosses the first page break.
const chapters = [
	[s(10, 20, 0), s(20, 30, 100), s(30, 40, 200)],
	[s(60, 70, 0), s(70, 80, 100)]
];
const PAGE = 150;

function book(first = chapters[0]) {
	const state = {
		chapter: 0,
		page: 0,
		marked: null as number | null,
		turns: [] as number[],
		loaded: [] as number[],
		missing: new Set<number>(),
		/** How often a sentence was marked, and looked for. */
		marks: 0,
		located: 0,
		fail: false
	};
	const view = {
		chapter: () => state.chapter,
		showChapter: async (chapter: number) => {
			state.chapter = chapter;
			state.page = 0;
		},
		page: (): Span => ({ from: state.page * PAGE, to: (state.page + 1) * PAGE }),
		mark: (sentence: { offset: number; length: number } | null) => {
			state.marks += 1;
			const span = sentence && view.locate(sentence);
			state.marked = span ? span.from : null;
			return span;
		},
		locate: (sentence: { offset: number; length: number }): Span | null => {
			state.located += 1;
			return state.missing.has(sentence.offset)
				? null
				: { from: sentence.offset, to: sentence.offset + sentence.length };
		},
		reveal: async (offset: number) => {
			state.page = Math.floor(offset / PAGE);
			state.turns.push(state.page);
		}
	};
	let now = 0;
	const follower = new Follower({
		view,
		chapters: 2,
		chapterAt: (t) => (t >= 60 ? 1 : t >= 10 ? 0 : null),
		load: async (chapter) => {
			state.loaded.push(chapter);
			if (state.fail) throw new Error('away');
			return chapter === 0 ? first : chapters[chapter];
		},
		now: () => now
	});
	return { state, follower, later: (ms: number) => (now += ms) };
}

describe('which sentence at which second', () => {
	it('is the last one that started', () => {
		expect(sentenceAt(chapters[0], 9)).toBe(-1);
		expect(sentenceAt(chapters[0], 10)).toBe(0);
		expect(sentenceAt(chapters[0], 29.9)).toBe(1);
		expect(sentenceAt(chapters[0], 99)).toBe(2);
	});

	it('is read in proportion of its time', () => {
		const sentence = chapters[0][1];
		const span = { from: 100, to: 200 };
		expect(voiceOffset(sentence, span, 20)).toBe(100);
		expect(voiceOffset(sentence, span, 25)).toBe(150);
		expect(voiceOffset(sentence, span, 30)).toBe(199);
	});

	it('"Listen" starts at the first sentence mostly on the page', () => {
		expect(firstFromPage(chapters[0], 0)?.offset).toBe(0);
		expect(firstFromPage(chapters[0], 150)?.offset).toBe(100);
		expect(firstFromPage(chapters[0], 160)?.offset).toBe(200);
		expect(firstFromPage(chapters[0], 300)).toBeNull();
	});

	it('goes on into the next chapter when the page has none', async () => {
		const { follower } = book();
		expect((await follower.first(0, 500))?.start).toBe(60);
		expect(await follower.first(1, 500)).toBeNull();
	});

	it('does not take a server that is away for a book without a voice', async () => {
		const { follower, state } = book();
		state.fail = true;
		await expect(follower.first(0, 0)).rejects.toThrow();
		// Asked once, not chapter by chapter to the end of the book.
		expect(state.loaded).toEqual([0]);
	});
});

describe('following', () => {
	it('marks, and turns the page when the voice gets over the break', async () => {
		const { state, follower } = book();
		await follower.update(12);
		expect(state.marked).toBe(0);
		await follower.update(24);
		expect(state.marked).toBe(100);
		expect(state.turns).toEqual([]);
		// Half of the sentence from 100 to 200 is over: character 150 is on the next page.
		await follower.update(25);
		expect(state.turns).toEqual([1]);
		await follower.update(26);
		expect(state.turns).toEqual([1]);
		expect(state.loaded).toEqual([0, 1]);
	});

	it('knows when the next sentence starts', async () => {
		const { follower } = book();
		expect(follower.startAfter(12)).toBeNull();
		await follower.update(12);
		expect(follower.startAfter(12)).toBe(20);
		expect(follower.startAfter(20)).toBe(30);
		expect(follower.startAfter(30)).toBeNull();
	});

	it('asks for each turn once, whatever the layout says', async () => {
		const { state, follower } = book();
		await follower.update(12);
		const before = state.turns.length;
		state.page = 5;
		await follower.update(13);
		state.page = 5;
		await follower.update(14);
		expect(state.turns.length - before).toBe(1);
	});

	it('changes the chapter with the voice, and stays while a heading is read', async () => {
		const { state, follower } = book();
		await follower.update(35);
		await follower.update(50);
		expect(state.chapter).toBe(0);
		expect(state.marked).toBeNull();
		await follower.update(61);
		expect(state.chapter).toBe(1);
		expect(state.marked).toBe(0);
		// A seek back.
		await follower.update(11);
		expect(state.chapter).toBe(0);
	});

	it('skips a sentence whose words are not there', async () => {
		const { state, follower } = book();
		state.missing.add(100);
		await follower.update(25);
		expect(state.marked).toBeNull();
		expect(state.turns).toEqual([]);
	});

	it('lets go of the pages and comes back to the voice', async () => {
		const { state, follower } = book();
		await follower.update(12);
		follower.letGo();
		state.page = 7;
		await follower.update(35);
		await follower.update(65);
		expect(state.page).toBe(7);
		expect(state.chapter).toBe(0);
		expect(follower.spoken?.span).toBeNull();
		await follower.back(65);
		expect(follower.attached).toBe(true);
		expect(state.chapter).toBe(1);
		expect(state.marked).toBe(0);
	});

	it('knows the sentence under a tap', async () => {
		const { follower } = book();
		await follower.update(12);
		expect(follower.sentenceIn(0, 120)?.start).toBe(20);
		expect(follower.sentenceIn(0, 320)).toBeNull();
	});

	it('marks a sentence once, however often the audio says where it is', async () => {
		const { state, follower } = book();
		for (let t = 10; t < 20; t += 0.25) await follower.update(t);
		expect(state.marks).toBe(1);
		await follower.update(20);
		expect(state.marks).toBe(2);
		// One whose words are not in the file is not looked for again and again either.
		state.missing.add(200);
		for (let t = 30; t < 40; t += 0.25) await follower.update(t);
		expect(state.marks).toBe(3);
	});

	it('marks it again when its chapter is back on screen', async () => {
		const { state, follower } = book();
		await follower.update(12);
		follower.letGo();
		state.chapter = 1;
		await follower.update(13);
		expect(follower.spoken?.span).toBeNull();
		state.chapter = 0;
		await follower.update(14);
		expect(state.marks).toBe(2);
		expect(follower.spoken?.span).toEqual({ from: 0, to: 100 });
	});

	it('looks only at the sentences near a tap', async () => {
		const list = Array.from({ length: 1000 }, (_, i) => s(i, i + 1, i * 100));
		const { state, follower } = book(list);
		await follower.update(12);
		state.located = 0;
		expect(follower.sentenceIn(0, 50_020)?.start).toBe(500);
		expect(state.located).toBe(1);
		// On no sentence: those whose words could be there, 4,000 characters to each side.
		state.missing = new Set(list.map((one) => one.offset));
		expect(follower.sentenceIn(0, 50_020)).toBeNull();
		expect(state.located).toBeLessThan(100);
	});

	it('does not look anywhere before the audio said where it is', async () => {
		const { state, follower } = book();
		await follower.relocated();
		expect(state.loaded).toEqual([]);
	});

	it('asks again for sentences only after a while when the server is away', async () => {
		const { state, follower, later } = book();
		state.fail = true;
		await follower.update(12);
		await follower.update(13);
		expect(state.loaded.filter((c) => c === 0)).toHaveLength(1);
		state.fail = false;
		later(11_000);
		await follower.update(14);
		expect(state.marked).toBe(0);
	});
});
