import { describe, expect, it } from 'vitest';
import cases from '../../../../fixtures/speech/clip-queue.json';
import { savedVoice, serverChoice, serverVoicesFor, withVoice } from './prefs';
import { ClipQueue, type QueueAction, type QueueEvent } from './clipQueue';
import { ServerUtterance, ServerVoice, type AudioLike } from './serverVoice';
import { Speaker, type SpeechState } from './speaker';

const written = (a: QueueAction) => ('text' in a ? `${a.do}:${a.text}` : a.do);

describe('the queue of sentences', () => {
	for (const { name, steps } of cases as unknown as {
		name: string;
		steps: [QueueEvent, string[]][];
	}[]) {
		it(name, () => {
			const queue = new ClipQueue();
			for (const [event, actions] of steps) {
				expect(queue.dispatch(event).map(written), JSON.stringify(event)).toEqual(actions);
			}
		});
	}
});

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

class FakeAudio implements AudioLike {
	src = '';
	playbackRate = 1;
	defaultPlaybackRate = 1;
	preservesPitch = false;
	onended: (() => void) | null = null;
	onerror: (() => void) | null = null;
	played: [string, number][] = [];
	async play() {
		this.played.push([this.src, this.playbackRate]);
	}
	pause() {}
}

function setup(fail: (text: string) => boolean) {
	const asked: string[] = [];
	const audio = new FakeAudio();
	const voice = new ServerVoice(
		async (text) => {
			asked.push(text);
			if (fail(text)) throw new Error('down');
			return new Blob([text]);
		},
		audio,
		// The URL names the text, so that what plays can be told.
		{ create: (blob) => `blob:${blob.size}`, revoke: () => {} }
	);
	return { voice, audio, asked };
}

describe('the server voice', () => {
	it('plays at the chosen speed, one sentence fetched ahead', async () => {
		const { voice, audio, asked } = setup(() => false);
		const ended: string[] = [];
		const one = new ServerUtterance('one', 'af_a', 'en', 1.5);
		one.onend = () => ended.push('one');
		voice.speak(one, () => ['three', 'four']);
		await settle();
		expect(asked).toEqual(['one', 'three']);
		expect(audio.played).toEqual([['blob:3', 1.5]]);
		expect(audio.preservesPitch).toBe(true);
		audio.onended?.();
		expect(ended).toEqual(['one']);
	});

	it('tries a sentence twice and then lets the speaker go on with another voice', async () => {
		const { voice, asked } = setup(() => true);
		const spoken: string[] = [];
		let server = true;
		let notices = 0;
		const states: SpeechState[] = [];
		const speaker = new Speaker<ServerUtterance | { text: string; onend: null; onerror: null }>({
			synth: {
				speak: (u, upcoming) => {
					if (u instanceof ServerUtterance) voice.speak(u, upcoming);
					else spoken.push(u.text);
				},
				cancel: () => voice.cancel()
			},
			utterance: (text) =>
				server ? new ServerUtterance(text, 'af_a', 'en', 1) : { text, onend: null, onerror: null },
			source: {
				first: async () => [{ text: 'Call me Ishmael.', show: () => {} }],
				next: async () => null,
				clear: () => {}
			},
			onState: (state) => states.push(state),
			onError: () => {
				throw new Error('no error is shown');
			},
			fallback: () => {
				server = false;
				notices += 1;
				return true;
			}
		});
		await speaker.start();
		await settle();
		await settle();
		expect(asked).toEqual(['Call me Ishmael.', 'Call me Ishmael.']);
		expect(spoken).toEqual(['Call me Ishmael.']);
		expect(notices).toBe(1);
		expect(speaker.state).toBe('playing');
	});
});

describe('the choice of voice', () => {
	const prefs = { rate: 1, voice: 'old', voices: {} };

	it('is kept per language, and a server voice does not cross to another', () => {
		const chosen = { ...prefs, ...withVoice(prefs, 'pt-BR', serverChoice('pf_dora')) };
		expect(savedVoice(chosen, 'pt')).toBe('server:pf_dora');
		expect(savedVoice(chosen, 'en')).toBe('old');
	});

	it('offers the server voices of the language, and those that name none', () => {
		const voices = [
			{ id: 'a', language: 'en-US' },
			{ id: 'b', language: 'pt-BR' },
			{ id: 'c', language: '' }
		];
		expect(serverVoicesFor(voices, 'pt').map((v) => v.id)).toEqual(['b', 'c']);
		expect(serverVoicesFor(voices, null)).toHaveLength(3);
	});
});
