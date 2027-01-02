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
	forgetSetupOriginals,
	keepSetupOriginals,
	loadAccountSettings,
	needsSetup,
	resetAccountSettings,
	restoreSetupOriginals,
	settingsAhead,
	takenOver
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

	it('mark the setup done and send what was chosen', async () => {
		server.get.mockResolvedValue(settings());
		await loadAccountSettings(1);
		server.update.mockImplementation(async (body) => settings(body));
		await finishSetup({ appearance: 'light' });
		expect(server.update).toHaveBeenLastCalledWith({ appearance: 'light', setup_done: true });
		expect(needsSetup()).toBe(false);
	});

	it('never hold anyone in the setup when the server does not take it', async () => {
		server.get.mockResolvedValue(settings());
		await loadAccountSettings(1);
		server.update.mockRejectedValue(new ApiError(500, 'internal', 'broken'));
		await finishSetup({ appearance: 'dark' });
		expect(needsSetup()).toBe(false);

		// The next start: still failing, and the server still says the setup is not done.
		resetAccountSettings();
		await loadAccountSettings(1);
		expect(needsSetup()).toBe(false);
		expect(account.settings?.appearance).toBe('dark');
		expect(theme.preference).toBe('dark');

		server.update.mockImplementation(async (body) => settings(body));
		await loadAccountSettings(1);
		expect(server.update).toHaveBeenLastCalledWith({ appearance: 'dark', setup_done: true });
	});

	it('let an account through when even a refused request cannot be retried', async () => {
		server.get.mockResolvedValue(settings());
		await loadAccountSettings(1);
		server.update.mockRejectedValue(new ApiError(400, 'invalid_request', 'no'));
		await finishSetup();
		expect(needsSetup()).toBe(false);
	});

	it('keep a newer choice when the answer to an older one arrives', async () => {
		server.get.mockResolvedValue(settings({ setup_done: true }));
		await loadAccountSettings(1);
		const answers: ((s: AccountSettings) => void)[] = [];
		server.update.mockImplementation(() => new Promise((done) => answers.push(done)));
		const first = chooseAppearance('light');
		const second = chooseAppearance('dark');
		await vi.waitFor(() => expect(answers).toHaveLength(1));
		answers[0](settings({ appearance: 'light', setup_done: true }));
		await first;
		expect(account.settings?.appearance).toBe('dark');
		await vi.waitFor(() => expect(answers).toHaveLength(2));
		answers[1](settings({ appearance: 'dark', setup_done: true }));
		await second;
		expect(account.settings?.appearance).toBe('dark');
	});

	it('take a preview back to what was there before, also after a reload', async () => {
		setThemePreference('light');
		server.get.mockResolvedValue(settings());
		await loadAccountSettings(1);
		keepSetupOriginals();
		setLanguage('pt-BR');
		setThemePreference('dark');

		// The tab is closed and opened again: the preview is what the browser now holds.
		resetAccountSettings();
		await loadAccountSettings(1);
		keepSetupOriginals();
		restoreSetupOriginals();
		expect(languageChoice()).toBeNull();
		expect(theme.preference).toBe('light');

		// Once used (or after "Continue") nothing is left to go back to.
		setThemePreference('dark');
		keepSetupOriginals();
		forgetSetupOriginals();
		restoreSetupOriginals();
		expect(theme.preference).toBe('dark');
	});
});

describe('the settings before the user is known', () => {
	it('are asked for only where somebody was signed in, and not asked for again', async () => {
		server.get.mockResolvedValue(settings({ ui_language: 'pt-BR' }));
		expect(await settingsAhead()).toBeNull();
		expect(server.get).not.toHaveBeenCalled();

		await loadAccountSettings(1);
		expect(server.get).toHaveBeenCalledTimes(1);
		await loadAccountSettings(1, settingsAhead());
		expect(server.get).toHaveBeenCalledTimes(2);
		expect(locale()).toBe('pt-BR');

		// Signed out: the next one starts without.
		resetAccountSettings();
		expect(await settingsAhead()).toBeNull();
	});

	it('are asked for again when they did not come', async () => {
		server.get.mockResolvedValueOnce(settings());
		await loadAccountSettings(1);
		server.get.mockRejectedValueOnce(new ApiError(0, 'network', 'away'));
		server.get.mockResolvedValueOnce(settings({ appearance: 'dark' }));
		await loadAccountSettings(1, settingsAhead());
		expect(theme.preference).toBe('dark');
	});

	it('are not believed when a change is still to be sent', async () => {
		server.get.mockResolvedValue(settings({ appearance: 'light' }));
		await loadAccountSettings(1);
		server.update.mockRejectedValueOnce(new ApiError(0, 'network', 'away'));
		await chooseAppearance('dark');
		const ahead = settingsAhead(); // still says light
		server.update.mockResolvedValue(settings({ appearance: 'dark' }));
		server.get.mockResolvedValue(settings({ appearance: 'dark' }));
		await loadAccountSettings(1, ahead);
		expect(theme.preference).toBe('dark');
	});

	it('tell when somebody else signed in with this browser, in another tab', async () => {
		server.get.mockResolvedValue(settings({ setup_done: true }));
		expect(takenOver()).toBe(false);
		await loadAccountSettings(1);
		expect(takenOver()).toBe(false);
		localStorage.setItem('moreader.account.signedIn', '2');
		expect(takenOver()).toBe(true);
		// This page's session ends: the other one's is not forgotten.
		resetAccountSettings();
		expect(localStorage.getItem('moreader.account.signedIn')).toBe('2');
		expect(takenOver()).toBe(false);
	});
});
