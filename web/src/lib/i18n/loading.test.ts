// The texts come one language at a time: what is on screen changes when they are there.
import { beforeEach, expect, it, vi } from 'vitest';

beforeEach(() => vi.resetModules());

it('starts with the language of the browser and fetches another when it is chosen', async () => {
	const i18n = await import('./index.svelte');
	await i18n.languageReady();
	expect(i18n.t('common.cancel')).toBe('Cancel');
	expect(i18n.hasMessage('common.cancel')).toBe(true);

	const shown = i18n.setLanguage('pt-BR');
	// Never half changed: the language in use is the one of the texts.
	expect(i18n.locale()).toBe('en');
	expect(i18n.t('common.cancel')).toBe('Cancel');
	expect(i18n.languageChoice()).toBe('pt-BR');
	await shown;
	expect(i18n.locale()).toBe('pt-BR');
	expect(i18n.t('common.cancel')).toBe('Cancelar');
});

it('shows the last choice, whichever texts arrive first', async () => {
	const i18n = await import('./index.svelte');
	await i18n.languageReady();
	const first = i18n.setLanguage('pt-BR');
	void i18n.setLanguage('en');
	await first;
	expect(i18n.locale()).toBe('en');
	expect(i18n.t('common.cancel')).toBe('Cancel');
});

it('keeps the language it has when the other cannot be loaded', async () => {
	const i18n = await import('./index.svelte');
	await i18n.languageReady();
	vi.doMock('./messages/pt-BR', () => {
		throw new Error('away');
	});
	await i18n.setLanguage('pt-BR');
	expect(i18n.locale()).toBe('en');
	expect(i18n.t('common.cancel')).toBe('Cancel');
	vi.doUnmock('./messages/pt-BR');
});
