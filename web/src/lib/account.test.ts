import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from './api/client';
import type { AccountSettings, SettingsPatch } from './api/settings';

const server = vi.hoisted(() => ({
	get: vi.fn<() => Promise<AccountSettings>>(),
	update: vi.fn<(body: SettingsPatch) => Promise<AccountSettings>>()
}));
vi.mock('./api/settings', () => ({ getSettings: server.get, updateSettings: server.update }));

import {
	account,
	applyAccountSettings,
	chooseAppearance,
	chooseLanguage,
	finishSetup,
	loadAccountSettings,
	needsSetup,
	resetAccountSettings
} from './account.svelte';
import { loadTargetLanguage, safeStorage } from './dictionary/language';
import { languageChoice, locale, setLanguage } from './i18n/index.svelte';
import { setThemePreference, theme } from './theme.svelte';

const settings = (patch: Partial<AccountSettings> = {}): AccountSettings => ({
	ui_language: null,
	appearance: null,
	translation_target: null,
	dictionaries: [],
	setup_done: false,
	...patch
});

/** A localStorage that works, whatever the test environment has. */
function memoryStorage(): Storage {
	const values = new Map<string, string>();
	return {
		getItem: (key: string) => values.get(key) ?? null,
		setItem: (key: string, value: string) => void values.set(key, value),
		removeItem: (key: string) => void values.delete(key),
		clear: () => values.clear(),
		key: (index: number) => [...values.keys()][index] ?? null,
		get length() {
			return values.size;
		}
	};
}

beforeEach(() => {
	vi.stubGlobal('localStorage', memoryStorage());
	server.get.mockReset();
	server.update.mockReset();
	resetAccountSettings();
	setLanguage(null);
	setThemePreference('system');
});

describe('account settings', () => {
	it('are applied to the browser when loaded, and a new account needs the setup', async () => {
		server.get.mockResolvedValue(
			settings({ ui_language: 'pt-BR', appearance: 'dark', translation_target: 'fr' })
		);
		await loadAccountSettings(1);
		expect(locale()).toBe('pt-BR');
		expect(theme.preference).toBe('dark');
		expect(loadTargetLanguage(safeStorage(), [])).toBe('fr');
		expect(needsSetup()).toBe(true);
	});

	it("leave the browser's own choices where the account never chose", () => {
		setLanguage('pt-BR');
		setThemePreference('light');
		applyAccountSettings(settings({ setup_done: true }));
		expect(languageChoice()).toBe('pt-BR');
		expect(theme.preference).toBe('light');
		applyAccountSettings(settings({ ui_language: 'system', appearance: 'system' }));
		expect(languageChoice()).toBeNull();
		expect(theme.preference).toBe('system');
	});

	it('ask for no setup when the server cannot say', async () => {
		server.get.mockRejectedValue(new ApiError(0, 'network', 'offline'));
		await loadAccountSettings(1);
		expect(account.settings).toBeNull();
		expect(needsSetup()).toBe(false);
	});

	it('send each choice to the server', async () => {
		server.get.mockResolvedValue(settings({ setup_done: true }));
		server.update.mockImplementation(async (body) => settings({ ...body, setup_done: true }));
		await loadAccountSettings(1);
		await chooseLanguage('pt-BR');
		await chooseAppearance('dark');
		expect(server.update.mock.calls.map((c) => c[0])).toEqual([
			{ ui_language: 'pt-BR' },
			{ appearance: 'dark' }
		]);
		await chooseLanguage(null);
		expect(server.update).toHaveBeenLastCalledWith({ ui_language: 'system' });
	});

	it('keep a choice made offline and send it at the next start, to the same account only', async () => {
		server.get.mockResolvedValue(settings({ setup_done: true }));
		await loadAccountSettings(1);
		server.update.mockRejectedValue(new ApiError(0, 'network', 'offline'));
		await chooseAppearance('dark');
		expect(theme.preference).toBe('dark');

		server.update.mockReset();
		server.update.mockImplementation(async (body) => settings({ ...body, setup_done: true }));
		await loadAccountSettings(2);
		expect(server.update).not.toHaveBeenCalled();
		await loadAccountSettings(1);
		expect(server.update).toHaveBeenCalledWith({ appearance: 'dark' });
		server.update.mockClear();
		await loadAccountSettings(1);
		expect(server.update).not.toHaveBeenCalled();
	});

	it('are not sent once signed out', async () => {
		await chooseAppearance('dark');
		expect(server.update).not.toHaveBeenCalled();
	});

	it('mark the setup done, and keep the screen when the server cannot be told', async () => {
		server.get.mockResolvedValue(settings());
		await loadAccountSettings(1);
		server.update.mockRejectedValueOnce(new ApiError(0, 'network', 'offline'));
		await expect(finishSetup()).rejects.toThrow('offline');
		expect(needsSetup()).toBe(true);
		server.update.mockImplementation(async (body) => settings(body));
		await finishSetup({ appearance: 'light' });
		expect(server.update).toHaveBeenLastCalledWith({ appearance: 'light', setup_done: true });
		expect(needsSetup()).toBe(false);
	});
});
