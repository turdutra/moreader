// Read-aloud: one sentence after another through the browser's speech synthesis. The synthesiser
// and the book are behind small interfaces, so the queue is tested with fakes.
//
// Pause is "stop and remember the sentence": `speechSynthesis.pause()` does not work on several
// mobile browsers, so resuming says the current sentence again from its start.
import { chunkText } from './sentences';

export interface Sentence {
	text: string;
	/** Highlight it (and turn the page to it). */
	show(): void;
}

export interface SpeechSource {
	/** The sentences from where the reader is; null when there is nothing to read. */
	first(): Promise<Sentence[] | null>;
	/** The next block of sentences; null at the end of the book. */
	next(): Promise<Sentence[] | null>;
	/** Remove the highlight. */
	clear(): void;
}

export interface Utterance {
	text: string;
	// `never`: the browser's events, or nothing for a fake, both fit.
	onend: ((event: never) => void) | null;
	/** The event's `error` is the browser's code, such as `interrupted` or `voice-unavailable`. */
	onerror: ((event: never) => void) | null;
}

export interface Synth<U extends Utterance> {
	speak(utterance: U): void;
	cancel(): void;
}

export type SpeechState = 'idle' | 'starting' | 'playing' | 'paused';

export interface SpeakerOptions<U extends Utterance> {
	synth: Synth<U>;
	/** A new utterance with the chosen voice and speed. */
	utterance: (text: string) => U;
	source: SpeechSource;
	onState: (state: SpeechState) => void;
	onError: (message: string) => void;
}

export class Speaker<U extends Utterance> {
	state: SpeechState = 'idle';
	private queue: Sentence[] = [];
	private index = 0;
	private chunk = 0;
	/** Every stop, pause or restart starts a new run; answers of older runs are ignored. */
	private run = 0;
	/** Kept until it ends: Chrome forgets the events of an utterance nobody refers to. */
	private current: U | null = null;

	constructor(private readonly options: SpeakerOptions<U>) {}

	/** Read from where the reader is now. */
	async start(): Promise<void> {
		const run = this.interrupt();
		this.set('starting');
		await this.load(run, () => this.options.source.first());
	}

	pause(): void {
		if (this.state !== 'playing' && this.state !== 'starting') return;
		this.interrupt();
		this.set('paused');
	}

	resume(): void {
		if (this.state !== 'paused') return;
		if (!this.queue[this.index]) return void this.start();
		const run = this.interrupt();
		this.set('playing');
		this.say(run);
	}

	/** The next (1) or previous (-1) sentence of the current block. */
	skip(delta: 1 | -1): void {
		if (this.state !== 'playing' && this.state !== 'paused') return;
		const run = this.interrupt();
		this.chunk = 0;
		this.index = Math.max(0, this.index + delta);
		if (this.state === 'paused') {
			if (this.index >= this.queue.length) this.index = this.queue.length - 1;
			this.queue[this.index]?.show();
			return;
		}
		this.say(run);
	}

	/** The voice or speed changed: say the current sentence again with it. */
	refresh(): void {
		if (this.state === 'playing') this.say(this.interrupt());
	}

	stop(): void {
		this.interrupt();
		this.queue = [];
		this.index = 0;
		this.chunk = 0;
		if (this.state !== 'idle') this.options.source.clear();
		this.set('idle');
	}

	private interrupt(): number {
		this.run += 1;
		this.current = null;
		this.options.synth.cancel();
		return this.run;
	}

	private set(state: SpeechState): void {
		this.state = state;
		this.options.onState(state);
	}

	private async load(run: number, block: () => Promise<Sentence[] | null>): Promise<void> {
		let sentences: Sentence[] | null;
		try {
			sentences = await block();
		} catch {
			if (run === this.run) this.fail('This part of the book cannot be read aloud.');
			return;
		}
		if (run !== this.run) return;
		if (!sentences) return this.stop();
		this.queue = sentences;
		this.index = 0;
		this.chunk = 0;
		this.set('playing');
		this.say(run);
	}

	private say(run: number): void {
		const sentence = this.queue[this.index];
		if (!sentence) return void this.load(run, () => this.options.source.next());
		const chunks = chunkText(sentence.text);
		if (this.chunk >= chunks.length) {
			this.index += 1;
			this.chunk = 0;
			return this.say(run);
		}
		if (this.chunk === 0) sentence.show();
		const utterance = this.options.utterance(chunks[this.chunk]);
		utterance.onend = () => {
			if (run !== this.run) return;
			this.chunk += 1;
			this.say(run);
		};
		utterance.onerror = (event: { error?: string }) => {
			if (run !== this.run) return;
			if (event.error === 'interrupted' || event.error === 'canceled') return;
			this.fail(
				event.error === 'not-allowed'
					? 'The browser blocked speech. Press play again.'
					: 'The browser could not speak with this voice.'
			);
		};
		this.current = utterance;
		this.options.synth.speak(utterance);
	}

	private fail(message: string): void {
		this.stop();
		this.options.onError(message);
	}
}
