import { describe, expect, it } from 'vitest';
import { chapterLanguage } from './language';

describe('chapterLanguage', () => {
	it('prefers what the chapter says, then the book', () => {
		expect(chapterLanguage('pt-BR', 'en', ['fr'])).toBe('pt-BR');
		expect(chapterLanguage(null, 'de', ['fr'])).toBe('de');
		expect(chapterLanguage('', null, [undefined, 'fr'])).toBe('fr');
		expect(chapterLanguage('!!', null, ['it'])).toBe('it');
	});
	it('guesses nothing', () => {
		expect(chapterLanguage(null, null, [null, ''])).toBeNull();
	});
});
