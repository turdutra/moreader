import { describe, expect, it, vi } from 'vitest';
import { ApiError } from '../api/client';
import { normalizeLookup } from './entries';
import { baseLanguage, loadTargetLanguage, saveTargetLanguage } from './language';
import { canDefine, createLookup, lookupText, type LookupDeps, type LookupState } from './lookup';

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
	const settle = () => new Promise((resolve) => setTimeout(resolve));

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

	it('asks only for what was asked, once, for exactly the selection', async () => {
		const t = setup();
		t.lookup.ask('dictionary', 'kicked the bucket.', 'en', 'pt');
		expect(t.last()).toMatchObject({ dictionary: 'loading', translation: 'hidden' });
		await settle();
		expect(t.deps.lookup).toHaveBeenCalledExactlyOnceWith('en', 'kicked the bucket', 'pt');
		expect(t.deps.translateText).not.toHaveBeenCalled();
		expect(t.last().entries[0].word).toBe('kicked the bucket');

		t.lookup.ask('translation', 'kicked the bucket.', 'en', 'pt');
		await settle();
		t.lookup.ask('dictionary', 'kicked the bucket.', 'en', 'pt');
		t.lookup.ask('translation', 'kicked the bucket.', 'en', 'pt');
		await settle();
		expect(t.deps.lookup).toHaveBeenCalledTimes(1);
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
	});

	it('asks again after a failure', async () => {
		const translateText = vi.fn().mockRejectedValueOnce(new Error('down')).mockResolvedValue('ok');
		const t = setup({ translateText });
		t.lookup.ask('translation', 'word', 'en', 'pt');
		await settle();
		expect(t.last()).toMatchObject({ translation: 'error', translationProblem: 'down' });
		t.lookup.ask('translation', 'word', 'en', 'pt');
		await settle();
		expect(t.last()).toMatchObject({ translation: 'ready', translated: 'ok' });
	});

	it('never shows the answer for an older selection', async () => {
		let release: (v: string) => void = () => {};
		const t = setup({
			translateText: (b) =>
				b.text === 'old' ? new Promise((resolve) => (release = resolve)) : Promise.resolve('new!')
		});
		t.lookup.ask('translation', 'old', 'en', 'pt');
		t.lookup.ask('translation', 'new', 'en', 'pt');
		await settle();
		release('stale');
		await settle();
		expect(t.last()).toMatchObject({ text: 'new', translated: 'new!' });
		t.lookup.ask('translation', 'old', 'en', 'pt');
		t.lookup.clear();
		release('later');
		await settle();
		expect(t.last()).toMatchObject({ text: '', translated: '' });
	});

	it('asks nothing on an older server, and no translation when it is off', async () => {
		const old = setup({ supported: false });
		old.lookup.ask('dictionary', 'word', 'en', 'pt');
		old.lookup.ask('translation', 'word', 'en', 'pt');
		await settle();
		expect(old.deps.dictionaries).not.toHaveBeenCalled();
		expect(old.deps.translateText).not.toHaveBeenCalled();

		const off = setup({ translate: false });
		off.lookup.ask('translation', 'word', 'en', 'pt');
		const same = setup();
		same.lookup.ask('translation', 'word', 'en', 'en');
		await settle();
		expect(off.deps.translateText).not.toHaveBeenCalled();
		expect(same.deps.translateText).not.toHaveBeenCalled();
	});

	it('says when there is no dictionary for the language, and hides it without the route', async () => {
		const none = setup();
		none.lookup.ask('dictionary', 'sana', 'fi', 'en');
		await settle();
		expect(none.last().dictionary).toBe('no-dictionary');
		expect(none.deps.lookup).not.toHaveBeenCalled();

		const missing = setup({
			dictionaries: async () => {
				throw new ApiError(404, 'not_found', 'Not found');
			}
		});
		missing.lookup.ask('dictionary', 'word', 'en', 'pt');
		await settle();
		expect(missing.last().dictionary).toBe('hidden');
	});

	it('looks up 1 to 3 words only, and translates up to its own limit', async () => {
		expect(canDefine('word', 'en')).toBe(true);
		expect(canDefine('“kick the bucket.”', 'en')).toBe(true);
		expect(canDefine('kick the bucket now', 'en')).toBe(false);
		// Hyphens and apostrophes join, dashes split, punctuation alone is no word.
		expect(canDefine('a well-to-do o’clock', 'en')).toBe(true);
		expect(canDefine('one - two , three', 'en')).toBe(true);
		expect(canDefine('one—two—three—four', 'en')).toBe(false);
		expect(canDefine('…', 'en')).toBe(false);
		expect(canDefine('吾輩は猫である。', 'ja')).toBe(true);
		expect(canDefine('吾輩は猫である。名前', 'ja')).toBe(false);
		// Quoted in an English book, or in one that does not say its language.
		expect(canDefine('吾輩は猫である。名前', 'en')).toBe(false);
		expect(canDefine('猫', 'en')).toBe(true);
		expect(canDefine('我 们 都 是 中 国 人 民 啊', 'zh')).toBe(false);

		const t = setup();
		t.lookup.ask('dictionary', 'one two three four', 'en', 'pt');
		expect(t.last().dictionary).toBe('hidden');
		t.lookup.ask('translation', 'a '.repeat(300), 'en', 'pt');
		expect(t.last().translation).toBe('loading');
		t.lookup.ask('translation', 'a '.repeat(800), 'en', 'pt');
		expect(t.last().translation).toBe('too-long');
		await settle();
		expect(t.deps.lookup).not.toHaveBeenCalled();
		expect(t.deps.translateText).toHaveBeenCalledTimes(1);
	});
});
