// The two groups of the first login and the settings (ADR 0020), rendered on the server side.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import DictionaryChoices from './DictionaryChoices.svelte';
import TranslateChoice from './TranslateChoice.svelte';

const nothing = () => undefined;

describe('translate and look up choices', () => {
	it('names each group and says in one line what it does', () => {
		const translate = render(TranslateChoice, { props: { value: 'pt', onchange: nothing } }).body;
		expect(translate).toContain('Translate sentences');
		expect(translate).toContain('Turns the text you select into your language.');
		expect(translate).toContain('Translate into');
		expect(translate).toMatch(/<option value="pt"[^>]*selected/);

		const words = render(DictionaryChoices, {
			props: { selected: ['en'], onchange: nothing }
		}).body;
		expect(words).toContain('Look up words');
		expect(words).toContain('explains what a word means');
		expect(words).toContain('English');
	});
});
