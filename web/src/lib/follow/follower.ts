// Following the voice (ADR 0040, level 2): which sentence is spoken at a moment of the audio, when
// the page turns, and letting go and returning. Pure: the book is behind `FollowView`.
import { SEARCH, type SentenceRef, type Span } from './text';

export interface TimedSentence extends SentenceRef {
	/** Seconds on the whole audiobook. */
	start: number;
	end: number;
}

export interface FollowView {
	/** The chapter on screen, as an index into the map's chapters. */
	chapter(): number | null;
	showChapter(chapter: number): Promise<void>;
	/** The part of that chapter on screen, in code points; null while unknown. */
	page(): Span | null;
	/** Mark the sentence and say where it is; null clears the mark (or: not found, no mark). */
	mark(sentence: SentenceRef | null): Span | null;
	/** Turn to the page with this code point. */
	reveal(offset: number): Promise<void>;
	/** Where a sentence is in the chapter on screen, without marking it. */
	locate(sentence: SentenceRef): Span | null;
}

export interface FollowOptions {
	view: FollowView;
	/** The sentences of a chapter, in order; empty when none are matched. */
	load(chapter: number): Promise<TimedSentence[]>;
	/** The chapter read at a moment, from the map; null outside what is paired. */
	chapterAt(seconds: number): number | null;
	/** How many chapters the map has. */
	chapters: number;
	/** The sentence now spoken changed, or following was let go or taken up again. */
	onChange?: () => void;
	now?: () => number;
}

/** A silence longer than this has no sentence marked (words the map does not have). */
export const GAP_S = 2;
/** A chapter whose sentences could not be loaded is asked for again after this. */
const RETRY_MS = 10_000;

/** The index of the last sentence that started at or before `t`, -1 before the first. */
export function sentenceAt(sentences: TimedSentence[], t: number): number {
	let low = 0;
	let high = sentences.length - 1;
	let found = -1;
	while (low <= high) {
		const middle = (low + high) >> 1;
		if (sentences[middle].start <= t) {
			found = middle;
			low = middle + 1;
		} else high = middle - 1;
	}
	return found;
}

/** The code point the voice is at, in proportion of the sentence's time. */
export function voiceOffset(sentence: TimedSentence, span: Span, t: number): number {
	const length = sentence.end - sentence.start;
	const share = length > 0 ? Math.min(1, Math.max(0, (t - sentence.start) / length)) : 1;
	return Math.min(span.to - 1, span.from + Math.floor(share * (span.to - span.from)));
}

export const onPage = (page: Span, offset: number) => offset >= page.from && offset < page.to;

/** The first sentence that is mostly at or after the start of the page. */
export function firstFromPage(sentences: TimedSentence[], from: number): TimedSentence | null {
	return sentences.find((s) => s.offset + s.length / 2 >= from) ?? null;
}

export interface Spoken {
	chapter: number;
	sentence: TimedSentence;
	/** Where it is in the file; null when its words were not found. */
	span: Span | null;
}

export class Follower {
	/** The pages go with the voice. */
	attached = true;
	spoken: Spoken | null = null;

	private chapter: number | null = null;
	private cache = new Map<number, TimedSentence[] | Promise<TimedSentence[]>>();
	private failed = new Map<number, { at: number; error: unknown }>();
	/** Where the audio was last said to be. */
	private time: number | null = null;
	private running: Promise<void> | null = null;
	private again = false;
	private stopped = false;
	/**
	 * The sentence that is marked in the chapter on screen, and where it is (null: looked for and not
	 * found). The audio says where it is several times a second, and marking it is work.
	 */
	private marked: { sentence: TimedSentence; span: Span | null } | null = null;
	/** The turn last asked for: never asked twice, so an odd layout cannot loop. */
	private asked = '';

	constructor(private readonly options: FollowOptions) {}

	/** The audio is at `t` seconds. */
	update(t: number): Promise<void> {
		this.time = t;
		this.again = true;
		this.running ??= this.drain();
		return this.running;
	}

	private async drain(): Promise<void> {
		try {
			while (this.again && !this.stopped) {
				this.again = false;
				if (this.time !== null) await this.step(this.time);
			}
		} finally {
			this.running = null;
		}
	}

	/** When the next sentence of this chapter starts; null when that is not known. */
	startAfter(t: number): number | null {
		const list = this.chapter === null ? null : this.cache.get(this.chapter);
		return Array.isArray(list) ? (list[sentenceAt(list, t) + 1]?.start ?? null) : null;
	}

	/** A page was turned by hand. */
	letGo(): void {
		if (!this.attached) return;
		this.attached = false;
		this.options.onChange?.();
	}

	/** "Back to the voice", or a tap on a sentence: `t` is where the audio is now. */
	back(t: number): Promise<void> {
		this.attached = true;
		this.asked = '';
		this.options.onChange?.();
		return this.update(t);
	}

	/** The page was laid out anew: look again whether the voice is on it. */
	relocated(): Promise<void> {
		return this.time === null ? Promise.resolve() : this.update(this.time);
	}

	stop(): void {
		this.stopped = true;
		this.unmark();
		this.spoken = null;
	}

	/** The sentence of the chapter on screen at a code point, for a tap on the text. */
	sentenceIn(chapter: number, offset: number): TimedSentence | null {
		const list = this.cache.get(chapter);
		if (!Array.isArray(list)) return null;
		// Only those whose words may be there are looked for, the likeliest first.
		const away = (s: TimedSentence) => Math.max(s.offset - offset, offset - s.offset - s.length, 0);
		const near = list.filter((s) => away(s) <= SEARCH).sort((a, b) => away(a) - away(b));
		const found = near.find((s) => {
			const span = this.options.view.locate(s);
			return span !== null && offset >= span.from && offset < span.to;
		});
		return found ?? null;
	}

	/**
	 * The first sentence from a place on, in this chapter or a later one; null when nothing is read from
	 * there on. Fails when that cannot be told.
	 */
	async first(chapter: number, offset: number): Promise<TimedSentence | null> {
		for (let c = chapter; c < this.options.chapters; c += 1) {
			const list = await this.sentences(c);
			const failed = this.failed.get(c);
			if (failed) throw failed.error;
			const found = firstFromPage(list, c === chapter ? offset : 0);
			if (found) return found;
		}
		return null;
	}

	/** Have the sentences of the chapter on screen, for taps. */
	async prepare(chapter: number): Promise<void> {
		await this.sentences(chapter);
	}

	private sentences(chapter: number): Promise<TimedSentence[]> {
		const known = this.cache.get(chapter);
		if (known) return Promise.resolve(known);
		const now = (this.options.now ?? Date.now)();
		if (now - (this.failed.get(chapter)?.at ?? -Infinity) < RETRY_MS) return Promise.resolve([]);
		this.failed.delete(chapter);
		const asked = this.options.load(chapter).then(
			(list) => {
				this.cache.set(chapter, list);
				return list;
			},
			(error: unknown) => {
				this.cache.delete(chapter);
				this.failed.set(chapter, { at: now, error });
				return [];
			}
		);
		this.cache.set(chapter, asked);
		return asked;
	}

	/** Does the chapter's stretch of audio hold `t`? */
	private async holds(chapter: number, t: number): Promise<boolean> {
		const list = await this.sentences(chapter);
		return list.length > 0 && t >= list[0].start && t <= list[list.length - 1].end + GAP_S;
	}

	/** The chapter the voice is in at `t`. */
	private async voiceChapter(t: number): Promise<number | null> {
		const current = this.chapter;
		if (current !== null) {
			if (await this.holds(current, t)) return current;
			if (current + 1 < this.options.chapters) {
				if (await this.holds(current + 1, t)) return current + 1;
				// Between this chapter and the next: a heading being read. Stay.
				const here = await this.sentences(current);
				const next = await this.sentences(current + 1);
				if (here.length && next.length && t > here[here.length - 1].end && t < next[0].start) {
					return current;
				}
			}
		}
		return this.options.chapterAt(t) ?? current;
	}

	private async step(t: number): Promise<void> {
		const chapter = await this.voiceChapter(t);
		if (this.stopped || chapter === null) return;
		const list = await this.sentences(chapter);
		if (this.stopped) return;
		if (this.chapter !== chapter) {
			this.chapter = chapter;
			this.asked = '';
		}
		// The next one ahead.
		if (chapter + 1 < this.options.chapters) void this.sentences(chapter + 1);

		const index = sentenceAt(list, t);
		const sentence = index < 0 ? null : list[index];
		const silent =
			sentence !== null && t > sentence.end + GAP_S && t < (list[index + 1]?.start ?? Infinity);

		const view = this.options.view;
		if (this.attached && view.chapter() !== chapter) {
			await view.showChapter(chapter);
			if (this.stopped) return;
		}
		if (!sentence || silent) {
			if (this.marked) this.unmark();
			this.setSpoken(null);
			return;
		}
		if (view.chapter() !== chapter) this.marked = null;
		else if (this.marked?.sentence !== sentence) {
			this.marked = { sentence, span: view.mark(sentence) };
		}
		const span = this.marked?.span ?? null;
		this.setSpoken({ chapter, sentence, span });
		if (!span || !this.attached) return;
		const page = view.page();
		if (!page) return;
		const offset = voiceOffset(sentence, span, t);
		if (onPage(page, offset)) return;
		const key = `${chapter}:${index}:${page.from}:${page.to}`;
		if (this.asked === key) return;
		this.asked = key;
		await view.reveal(offset);
	}

	private unmark(): void {
		this.marked = null;
		this.options.view.mark(null);
	}

	private setSpoken(spoken: Spoken | null): void {
		const changed =
			this.spoken?.sentence !== spoken?.sentence || !this.spoken?.span !== !spoken?.span;
		this.spoken = spoken;
		if (changed) this.options.onChange?.();
	}
}
