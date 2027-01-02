import { describe, expect, it } from 'vitest';
import { loadSpeechPrefs, pickVoice, saveSpeechPrefs, voicesFor } from './prefs';
import { chunkText, sentencesFromSsml } from './sentences';
import { Speaker, type Sentence, type SpeechSource, type SpeechState } from './speaker';

describe('sentences from SSML', () => {
	it('cuts at the marks, drops tags and decodes entities', () => {
		const ssml =
			'<speak xmlns="http://www.w3.org/2001/10/synthesis" xml:lang="en">' +
			'<mark name="0"/>Tom &amp; <emphasis>Jerry</emphasis> ran. ' +
			'<mark name="1"/>They<break/>stopped&#33; <mark name="2"/>  <mark name="3"/>…</speak>';
		expect(sentencesFromSsml(ssml)).toEqual([
			{ mark: '0', text: 'Tom & Jerry ran.' },
			{ mark: '1', text: 'They stopped!' }
		]);
	});

	it('keeps text before the first mark, and CDATA', () => {
		expect(sentencesFromSsml('<speak>Intro <mark name="a"></mark><![CDATA[a<b]]></speak>')).toEqual(
			[
				{ mark: null, text: 'Intro' },
				{ mark: 'a', text: 'a<b' }
			]
		);
		expect(sentencesFromSsml('<speak/>')).toEqual([]);
	});

	it('cuts long sentences at punctuation or spaces', () => {
		expect(chunkText('short one', 50)).toEqual(['short one']);
		expect(chunkText('aaaa bbbb cccc, dddd eeee ffff gggg', 20)).toEqual([
			'aaaa bbbb cccc,',
			'dddd eeee ffff gggg'
		]);
		expect(chunkText('x'.repeat(45), 20).map((c) => c.length)).toEqual([20, 20, 5]);
		expect(chunkText('  ')).toEqual([]);
	});
});

class FakeUtterance {
	onend: (() => void) | null = null;
	onerror: ((e: { error?: string }) => void) | null = null;
	constructor(readonly text: string) {}
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function setup(blocks: string[][]) {
	const spoken: FakeUtterance[] = [];
	const shown: string[] = [];
	const states: SpeechState[] = [];
	const errors: string[] = [];
	let cancels = 0;
	let cleared = 0;
	let at = 0;
	const block = (texts: string[] | undefined): Sentence[] | null =>
		texts?.map((text) => ({ text, show: () => shown.push(text) })) ?? null;
	const source: SpeechSource = {
		first: async () => block(blocks[(at = 0)]),
		next: async () => block(blocks[(at += 1)]),
		clear: () => (cleared += 1)
	};
	const speaker = new Speaker<FakeUtterance>({
		synth: { speak: (u) => spoken.push(u), cancel: () => (cancels += 1) },
		utterance: (text) => new FakeUtterance(text),
		source,
		onState: (s) => states.push(s),
		onError: (m) => errors.push(m)
	});
	const finish = async () => {
		spoken.at(-1)?.onend?.();
		await settle();
	};
	const texts = () => spoken.map((u) => u.text);
	return {
		speaker,
		spoken,
		shown,
		states,
		errors,
		finish,
		texts,
		cleared: () => cleared,
		cancels: () => cancels
	};
}

describe('the read-aloud queue', () => {
	it('says one sentence after another, across blocks, then stops', async () => {
		const t = setup([['One.', 'Two.'], ['Three.']]);
		await t.speaker.start();
		expect(t.texts()).toEqual(['One.']);
		await t.finish();
		await t.finish();
		expect(t.texts()).toEqual(['One.', 'Two.', 'Three.']);
		expect(t.shown).toEqual(['One.', 'Two.', 'Three.']);
		await t.finish();
		expect(t.speaker.state).toBe('idle');
		expect(t.cleared()).toBe(1);
	});

	it('pauses and resumes at the same sentence; old events are ignored', async () => {
		const t = setup([['One.', 'Two.']]);
		await t.speaker.start();
		const first = t.spoken[0];
		t.speaker.pause();
		expect(t.speaker.state).toBe('paused');
		first.onend?.();
		expect(t.texts()).toEqual(['One.']);
		t.speaker.resume();
		expect(t.texts()).toEqual(['One.', 'One.']);
		first.onerror?.({ error: 'synthesis-failed' });
		expect(t.errors).toEqual([]);
		expect(t.speaker.state).toBe('playing');
	});

	it('skips forward and back', async () => {
		const t = setup([['One.', 'Two.', 'Three.']]);
		await t.speaker.start();
		t.speaker.skip(1);
		t.speaker.skip(1);
		t.speaker.skip(-1);
		expect(t.texts()).toEqual(['One.', 'Two.', 'Three.', 'Two.']);
		t.speaker.pause();
		t.speaker.skip(-1);
		expect(t.shown.at(-1)).toBe('One.');
		t.speaker.resume();
		expect(t.texts().at(-1)).toBe('One.');
	});

	it('says a long sentence in pieces, highlighting it once', async () => {
		const long = `${'word '.repeat(60)}end.`;
		const t = setup([[long]]);
		await t.speaker.start();
		await t.finish();
		expect(t.spoken).toHaveLength(2);
		expect(t.shown).toEqual([long]);
	});

	it('stops with a message when the browser cannot speak, not when it was interrupted', async () => {
		const t = setup([['One.']]);
		await t.speaker.start();
		t.spoken[0].onerror?.({ error: 'interrupted' });
		expect(t.speaker.state).toBe('playing');
		t.spoken[0].onerror?.({ error: 'voice-unavailable' });
		expect(t.speaker.state).toBe('idle');
		expect(t.errors).toEqual(['The browser could not speak with this voice.']);
	});

	it('stop cancels, clears the highlight and drops a block still on its way', async () => {
		const t = setup([['One.']]);
		const started = t.speaker.start();
		t.speaker.stop();
		await started;
		expect(t.spoken).toEqual([]);
		expect(t.speaker.state).toBe('idle');
		expect(t.cancels()).toBeGreaterThan(0);
		expect(t.cleared()).toBe(1);
	});

	it('has nothing to read in an empty book', async () => {
		const t = setup([]);
		await t.speaker.start();
		expect(t.speaker.state).toBe('idle');
	});
});

describe('voice and speed', () => {
	const voices = [
		{ voiceURI: 'de', name: 'Anna', lang: 'de-DE', default: true },
		{ voiceURI: 'gb', name: 'Kate', lang: 'en_GB' },
		{ voiceURI: 'us', name: 'Sam', lang: 'en-US' }
	];

	it('offers the voices of the book’s language, else all', () => {
		expect(voicesFor(voices, 'en').map((v) => v.voiceURI)).toEqual(['gb', 'us']);
		expect(voicesFor(voices, 'fi')).toHaveLength(3);
		expect(voicesFor(voices, null)).toHaveLength(3);
		expect(pickVoice(voices, 'en', 'us')?.voiceURI).toBe('us');
		expect(pickVoice(voices, 'en', 'de')?.voiceURI).toBe('gb');
		expect(pickVoice(voices, null, '')?.voiceURI).toBe('de');
		expect(pickVoice([], 'en', 'us')).toBeNull();
	});

	it('remembers the choice and survives a refusing storage', () => {
		const data = new Map<string, string>();
		const storage = {
			getItem: (k: string) => data.get(k) ?? null,
			setItem: (k: string, v: string) => void data.set(k, v)
		};
		saveSpeechPrefs(storage, { rate: 1.5, voice: 'gb', voices: { en: 'gb' } });
		expect(loadSpeechPrefs(storage)).toEqual({ rate: 1.5, voice: 'gb', voices: { en: 'gb' } });
		const blocked = {
			getItem: () => {
				throw new Error('SecurityError');
			},
			setItem: () => {
				throw new Error('QuotaExceededError');
			}
		};
		expect(loadSpeechPrefs(blocked)).toEqual({ rate: 1, voice: '', voices: {} });
		expect(() => saveSpeechPrefs(blocked, { rate: 2, voice: '', voices: {} })).not.toThrow();
	});
});
