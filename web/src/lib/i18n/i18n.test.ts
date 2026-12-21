// The runtime of the message catalog (i18n/README.md): formatting, language detection and t().
import { afterEach, describe, expect, it, vi } from 'vitest';
import { detectLocale, format, localeOfTag } from './format';
import {
	hasMessage,
	serverErrorText,
	setLanguage,
	locale,
	languageChoice,
	t
} from './index.svelte';

afterEach(() => {
	setLanguage(null);
	vi.unstubAllGlobals();
});

describe('format', () => {
	it('puts values where their names are, and leaves unknown names alone', () => {
		expect(format('Found {what} in {place}', { what: 'a book', place: 'Books' })).toBe(
			'Found a book in Books'
		);
		expect(format('Hello {name}', {})).toBe('Hello {name}');
		expect(format('100% {done}', { done: 'sure' })).toBe('100% sure');
	});

	it('does not read values as messages', () => {
		expect(format('“{title}”', { title: '{other} # it' })).toBe('“{other} # it”');
	});

	it('chooses the plural form and puts the number for #', () => {
		const message = '{count, plural, one {# book by {who}} other {# books by {who}}}';
		expect(format(message, { count: 1, who: 'Ann' })).toBe('1 book by Ann');
		expect(format(message, { count: 0, who: 'Ann' })).toBe('0 books by Ann');
		expect(format(message, { count: 12, who: 'Ann' })).toBe('12 books by Ann');
	});
});

describe('the language', () => {
	it('is the saved choice, then the browser’s, then English', () => {
		expect(detectLocale('pt-BR', ['en-US'])).toBe('pt-BR');
		expect(detectLocale(null, ['pt-PT', 'en'])).toBe('pt-BR');
		expect(detectLocale(null, ['de-DE', 'pt-BR'])).toBe('pt-BR');
		expect(detectLocale(null, ['en-GB', 'pt-BR'])).toBe('en');
		expect(detectLocale(null, ['de', 'fr'])).toBe('en');
		expect(detectLocale('xx', [])).toBe('en');
		expect(localeOfTag('pt_BR')).toBe('pt-BR');
		expect(localeOfTag('es')).toBeNull();
	});

	it('follows the choice at once and remembers it in the browser', () => {
		const stored = new Map<string, string>();
		vi.stubGlobal('localStorage', {
			getItem: (k: string) => stored.get(k) ?? null,
			setItem: (k: string, v: string) => stored.set(k, v),
			removeItem: (k: string) => stored.delete(k)
		});
		const html = { lang: 'en' };
		vi.stubGlobal('document', { documentElement: html });

		setLanguage('pt-BR');
		expect(locale()).toBe('pt-BR');
		expect(languageChoice()).toBe('pt-BR');
		expect(html.lang).toBe('pt-BR');
		expect(stored.get('moreader.language')).toBe('pt-BR');
		expect(t('common.cancel')).toBe('Cancelar');
		expect(t('common.books', { count: 2 })).toBe('2 livros');

		setLanguage(null);
		expect(stored.has('moreader.language')).toBe(false);
		expect(html.lang).toBe(locale());
	});

	it('words the errors of the server it knows, and keeps the server’s words for the others', () => {
		setLanguage('pt-BR');
		expect(serverErrorText('last_admin', 'The last admin cannot be deleted.')).toBe(
			'O último administrador não pode ser excluído nem rebaixado.'
		);
		expect(serverErrorText('root_in_use', 'Another library already uses /b.')).toContain(
			'Another library already uses /b.'
		);
		expect(serverErrorText('brand_new_code', 'Something new.')).toBe('Something new.');
		expect(hasMessage('common.cancel')).toBe(true);
		expect(hasMessage('common.nope')).toBe(false);
	});
});
