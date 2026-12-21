import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '../api/client';
import { normalizeLookup } from './entries';
import { baseLanguage, loadTargetLanguage, saveTargetLanguage } from './language';
import { createLookup, lookupText, type LookupDeps, type LookupState } from './lookup';

describe('languages', () => {
	it('keeps the base of a tag', () => {
		expect(baseLanguage('en-GB')).toBe('en');
		expect(baseLanguage('pt_BR')).toBe('pt');
		expect(baseLanguage('eng')).toBe('en');
		for (const none of ['und', '', 'not a tag', null, 7]) expect(baseLanguage(none)).toBeNull();
	});

	it('takes the target from the setting, else the browser', () => {
		const data = new Map<string, string>();
		const storage = {
			getItem: (k: string) => data.get(k) ?? null,
			setItem: (k: string, v: string) => void data.set(k, v)
		};
		expect(loadTargetLanguage(storage, ['pt-PT', 'en'])).toBe('pt');
		saveTargetLanguage(storage, 'fr');
		expect(loadTargetLanguage(storage, ['pt-PT'])).toBe('fr');
		expect(loadTargetLanguage(null, [])).toBe('en');
	});
});

describe('dictionary entries', () => {
	const word = { word: 'kick', pos: 'verb', match: 'word', senses: [{ gloss: 'to strike' }] };
	const phrase = {
		word: 'kick the bucket',
		match: 'phrase',
		senses: [{ glosses: ['to die'], examples: [{ text: 'He kicked it.' }] }],
		translations: [{ word: 'bater as botas' }]
	};

	it('puts the phrase first, whatever the order of the answer', () => {
		const entries = normalizeLookup({ entries: [word, phrase] });
		expect(entries.map((e) => e.word)).toEqual(['kick the bucket', 'kick']);
		expect(entries[0]).toEqual({
			word: 'kick the bucket',
			pos: null,
			match: 'phrase',
			senses: [{ gloss: 'to die', examples: ['He kicked it.'] }],
			translations: ['bater as botas']
		});
	});

	it('reads phrase and words groups too', () => {
		const entries = normalizeLookup({
			phrase: [{ word: 'figure out', glosses: ['to understand'] }],
			words: [{ word: 'figure', entries: [{ word: 'figure', senses: ['a shape'] }] }]
		});
		expect(entries.map((e) => [e.word, e.match])).toEqual([
			['figure out', 'phrase'],
			['figure', 'word']
		]);
	});

	it('leaves out what it does not understand', () => {
		expect(normalizeLookup(null)).toEqual([]);
		expect(normalizeLookup('x')).toEqual([]);
		expect(normalizeLookup({ entries: [{}, { word: 'a' }, 3] })).toEqual([]);
	});
});

describe('the popup’s lookup', () => {
	beforeEach(() => vi.useFakeTimers());
	afterEach(() => vi.useRealTimers());

	function setup(more: Partial<LookupDeps> = {}) {
		const states: LookupState[] = [];
		const deps = {
			supported: true,
			translate: true,
			dictionaries: vi.fn(async () => [{ lang: 'en' }]),
			lookup: vi.fn(async (_lang: string, q: string) => ({
				entries: [{ word: q, match: 'phrase', senses: ['meaning'] }]
			})),
			translateText: vi.fn(async (b: { text: string }) => `[${b.text}]`),
			onChange: (s: LookupState) => states.push(s),
			delayMs: 100,
			...more
		};
		const lookup = createLookup(deps);
		return { lookup, deps, last: () => states.at(-1)! };
	}

	it('trims punctuation around the selection, not inside it', () => {
		expect(lookupText(' “kicked the\nbucket.” ')).toBe('kicked the bucket');
		expect(lookupText("it's")).toBe("it's");
		expect(lookupText('…')).toBe('');
	});

	it('waits for the selection to settle, then asks once for exactly it', async () => {
		const t = setup();
		t.lookup.select('kicked', 'en', 'pt');
		await vi.advanceTimersByTimeAsync(50);
		t.lookup.select('kicked the', 'en', 'pt');
		await vi.advanceTimersByTimeAsync(50);
		t.lookup.select('kicked the bucket', 'en', 'pt');
		expect(t.last()).toMatchObject({ dictionary: 'loading', translation: 'loading' });
		await vi.advanceTimersByTimeAsync(100);
		expect(t.deps.lookup).toHaveBeenCalledTimes(1);
		expect(t.deps.lookup).toHaveBeenCalledWith('en', 'kicked the bucket', 'pt');
		expect(t.deps.translateText).toHaveBeenCalledExactlyOnceWith({
			text: 'kicked the bucket',
			source: 'en',
			target: 'pt'
		});
		expect(t.last()).toMatchObject({
			dictionary: 'ready',
			translation: 'ready',
			translated: '[kicked the bucket]'
		});
		expect(t.last().entries[0].word).toBe('kicked the bucket');
	});

	it('never shows the answer for an older selection', async () => {
		let release: (v: string) => void = () => {};
		const t = setup({
			translateText: (b) =>
				b.text === 'old' ? new Promise((resolve) => (release = resolve)) : Promise.resolve('new!')
		});
		t.lookup.select('old', 'en', 'pt');
		await vi.advanceTimersByTimeAsync(100);
		t.lookup.select('new', 'en', 'pt');
		await vi.advanceTimersByTimeAsync(100);
		release('stale');
		await vi.advanceTimersByTimeAsync(1);
		expect(t.last()).toMatchObject({ text: 'new', translated: 'new!' });
	});

	it('asks nothing on an older server, and no translation when it is off', async () => {
		const old = setup({ supported: false });
		old.lookup.select('word', 'en', 'pt');
		await vi.advanceTimersByTimeAsync(500);
		expect(old.deps.dictionaries).not.toHaveBeenCalled();
		expect(old.deps.translateText).not.toHaveBeenCalled();

		const off = setup({ translate: false });
		off.lookup.select('word', 'en', 'pt');
		await vi.advanceTimersByTimeAsync(100);
		expect(off.last()).toMatchObject({ translation: 'hidden', dictionary: 'ready' });
		expect(off.deps.translateText).not.toHaveBeenCalled();

		const same = setup();
		same.lookup.select('word', 'en', 'en');
		await vi.advanceTimersByTimeAsync(100);
		expect(same.deps.translateText).not.toHaveBeenCalled();
	});

	it('says when there is no dictionary for the language, and hides it without the route', async () => {
		const none = setup();
		none.lookup.select('sana', 'fi', 'en');
		await vi.advanceTimersByTimeAsync(100);
		expect(none.last().dictionary).toBe('no-dictionary');
		expect(none.deps.lookup).not.toHaveBeenCalled();

		const missing = setup({
			dictionaries: async () => {
				throw new ApiError(404, 'not_found', 'Not found');
			}
		});
		missing.lookup.select('word', 'en', 'pt');
		await vi.advanceTimersByTimeAsync(100);
		expect(missing.last().dictionary).toBe('hidden');
	});

	it('does not send what is too long, and forgets on clear', async () => {
		const t = setup();
		t.lookup.select('a '.repeat(150), 'en', 'pt');
		await vi.advanceTimersByTimeAsync(100);
		expect(t.last()).toMatchObject({ dictionary: 'too-long', translation: 'ready' });
		expect(t.deps.lookup).not.toHaveBeenCalled();
		t.lookup.select('a '.repeat(800), 'en', 'pt');
		await vi.advanceTimersByTimeAsync(100);
		expect(t.last().translation).toBe('too-long');
		t.lookup.select('word', 'en', 'pt');
		t.lookup.clear();
		await vi.advanceTimersByTimeAsync(500);
		expect(t.last().text).toBe('');
		expect(t.deps.lookup).not.toHaveBeenCalled();
	});
});
