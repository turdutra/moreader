// Says sentences with the voices of the server's speech server (ADR 0039): the audio is fetched
// ahead (ClipQueue), kept in memory only and played through one audio element. It has the shape of
// the browser's synthesiser, so the Speaker works with either.
import { ClipQueue, type QueueEvent } from './clipQueue';
import type { Synth, Utterance } from './speaker';

export class ServerUtterance implements Utterance {
	onend: ((event: never) => void) | null = null;
	onerror: ((event: never) => void) | null = null;

	constructor(
		readonly text: string,
		readonly voice: string,
		readonly language: string,
		readonly rate: number
	) {}
}

export type FetchClip = (
	text: string,
	voice: string,
	language: string,
	signal: AbortSignal
) => Promise<Blob>;

/** What is used of an `HTMLAudioElement`. */
export interface AudioLike {
	src: string;
	playbackRate: number;
	defaultPlaybackRate: number;
	preservesPitch: boolean;
	onended: ((event: never) => void) | null;
	onerror: ((event: never) => void) | null;
	play(): Promise<void>;
	pause(): void;
}

export interface Urls {
	create(blob: Blob): string;
	revoke(url: string): void;
}

const browserUrls: Urls = {
	create: (blob) => URL.createObjectURL(blob),
	revoke: (url) => URL.revokeObjectURL(url)
};

function report(utterance: ServerUtterance, error: string): void {
	(utterance.onerror as ((event: { error: string }) => void) | null)?.({ error });
}

export class ServerVoice implements Synth<ServerUtterance> {
	private queue = new ClipQueue();
	private voice = '';
	private utterance: ServerUtterance | null = null;
	private readonly blobs = new Map<string, Blob>();
	private readonly fetching = new Map<string, AbortController>();
	private url: string | null = null;

	constructor(
		private readonly fetch: FetchClip,
		private readonly audio: AudioLike,
		private readonly urls: Urls = browserUrls
	) {}

	speak(utterance: ServerUtterance, upcoming?: () => string[]): void {
		// What was fetched is in the other voice.
		if (utterance.voice !== this.voice) this.close();
		this.voice = utterance.voice;
		this.utterance = utterance;
		this.run(['say', utterance.text, upcoming?.() ?? []]);
	}

	cancel(): void {
		this.utterance = null;
		this.run(['stop']);
	}

	/** Forget everything that was fetched. */
	close(): void {
		this.utterance = null;
		this.run(['close']);
		this.release();
	}

	/** Let go of the audio that was played. */
	private release(): void {
		this.audio.onended = null;
		this.audio.onerror = null;
		if (this.url !== null) this.urls.revoke(this.url);
		this.url = null;
	}

	private run(event: QueueEvent): void {
		for (const action of this.queue.dispatch(event)) {
			if (action.do === 'halt') {
				this.audio.onended = null;
				this.audio.onerror = null;
				this.audio.pause();
			} else if (action.do === 'fetch') this.load(action.text);
			else if (action.do === 'abort') {
				this.fetching.get(action.text)?.abort();
				this.fetching.delete(action.text);
			} else if (action.do === 'drop') this.blobs.delete(action.text);
			else if (action.do === 'play') this.play(action.text);
			else if (this.utterance) report(this.utterance, 'server');
		}
	}

	private load(text: string): void {
		const abort = new AbortController();
		this.fetching.set(text, abort);
		const language = this.utterance?.language ?? '';
		const done = (blob: Blob | null) => {
			if (this.fetching.get(text) !== abort) return;
			this.fetching.delete(text);
			if (blob) this.blobs.set(text, blob);
			this.run([blob ? 'ready' : 'failed', text]);
		};
		void this.fetch(text, this.voice, language, abort.signal).then(done, () => done(null));
	}

	private play(text: string): void {
		const blob = this.blobs.get(text);
		const utterance = this.utterance;
		if (!blob || !utterance) return;
		this.release();
		this.url = this.urls.create(blob);
		const audio = this.audio;
		audio.onended = () => {
			if (utterance !== this.utterance) return;
			this.run(['ended']);
			(utterance.onend as (() => void) | null)?.();
		};
		audio.onerror = () => {
			if (utterance === this.utterance) report(utterance, 'server');
		};
		audio.src = this.url;
		audio.preservesPitch = true;
		// Setting a source resets the speed to the default one.
		audio.defaultPlaybackRate = utterance.rate;
		audio.playbackRate = utterance.rate;
		audio.play().catch((error: unknown) => {
			if (utterance !== this.utterance) return;
			const name = (error as { name?: string } | null)?.name;
			if (name === 'AbortError') return;
			report(utterance, name === 'NotAllowedError' ? 'not-allowed' : 'server');
		});
	}
}

/** 50 ms of silence, as a WAV file. */
function silence(): Blob {
	const samples = 400;
	const bytes = new Uint8Array(44 + samples).fill(128, 44);
	const view = new DataView(bytes.buffer);
	const text = (at: number, value: string) =>
		[...value].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
	text(0, 'RIFF');
	view.setUint32(4, 36 + samples, true);
	text(8, 'WAVEfmt ');
	view.setUint32(16, 16, true);
	view.setUint16(20, 1, true);
	view.setUint16(22, 1, true);
	view.setUint32(24, 8000, true);
	view.setUint32(28, 8000, true);
	view.setUint16(32, 1, true);
	view.setUint16(34, 8, true);
	text(36, 'data');
	view.setUint32(40, samples, true);
	return new Blob([bytes], { type: 'audio/wav' });
}

let element: HTMLAudioElement | null = null;

/** The one element read aloud plays through. */
export function speechAudio(): HTMLAudioElement {
	element ??= new Audio();
	return element;
}

/**
 * Call from a tap: some browsers only let an element play by itself after it was once started by
 * one, and the first sentence only arrives later.
 */
export function unlockSpeechAudio(): void {
	const audio = speechAudio();
	if (!audio.paused) return;
	const url = URL.createObjectURL(silence());
	audio.src = url;
	const done = () => URL.revokeObjectURL(url);
	audio.play().then(done, done);
}
