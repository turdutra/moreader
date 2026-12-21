// The settings of the signed-in account (ADR 0025). They are applied to this browser when the
// session starts; a choice made here is applied at once and sent to the server. localStorage keeps
// the choices too (i18n, theme.ts, dictionary/language.ts): that is what is used before signing in
// and when the server cannot be reached. A change that could not be sent is kept and sent at the
// next start.
import { ApiError } from './api/client';
import {
	getSettings,
	updateSettings,
	type AccountSettings,
	type SettingsPatch
} from './api/settings';
import { safeStorage, saveTargetLanguage } from './dictionary/language';
import { isLocale } from './i18n/format';
import { setLanguage, type Locale } from './i18n/index.svelte';
import { setThemePreference } from './theme.svelte';
import type { ThemePreference } from './theme';

export const account = $state<{ settings: AccountSettings | null }>({ settings: null });

const PENDING_KEY = 'moreader.account.pending';

let userId: number | null = null;
/** Changes are sent one after the other, in the order they were made. */
let queue: Promise<unknown> = Promise.resolve();

/** True when the account has not been through the first-login setup (and the server said so). */
export function needsSetup(): boolean {
	return account.settings !== null && !account.settings.setup_done;
}

function loadPending(id: number): SettingsPatch | null {
	try {
		const saved = JSON.parse(safeStorage()?.getItem(PENDING_KEY) ?? 'null') as {
			user?: number;
			patch?: SettingsPatch;
		} | null;
		return saved?.user === id && saved.patch ? saved.patch : null;
	} catch {
		return null;
	}
}

function savePending(id: number, patch: SettingsPatch | null): void {
	try {
		if (patch === null) safeStorage()?.removeItem(PENDING_KEY);
		else safeStorage()?.setItem(PENDING_KEY, JSON.stringify({ user: id, patch }));
	} catch {
		// Private mode: a change that could not be sent is then only this browser's.
	}
}

/** Put what the account chose on this browser. A value never chosen leaves the browser's own. */
export function applyAccountSettings(s: AccountSettings): void {
	if (s.ui_language) setLanguage(isLocale(s.ui_language) ? s.ui_language : null);
	if (s.appearance) setThemePreference(s.appearance);
	if (s.translation_target) saveTargetLanguage(safeStorage(), s.translation_target);
}

/** Fetch and apply the settings of user `id`. Never fails: without them the app just goes on. */
export async function loadAccountSettings(id: number): Promise<void> {
	userId = id;
	try {
		const pending = loadPending(id);
		if (pending) await send(id, pending);
		const settings = await getSettings();
		account.settings = settings;
		applyAccountSettings(settings);
	} catch {
		account.settings = null;
	}
}

export function resetAccountSettings(): void {
	userId = null;
	account.settings = null;
}

/** Send `patch`, together with anything still waiting; keep it when the server cannot be reached. */
async function send(id: number, patch: SettingsPatch): Promise<AccountSettings | null> {
	const all = { ...loadPending(id), ...patch };
	try {
		const settings = await updateSettings(all);
		savePending(id, null);
		return settings;
	} catch (e) {
		const retry = !(e instanceof ApiError) || e.status === 0 || e.status >= 500 || e.status === 429;
		savePending(id, retry ? all : null);
		return null;
	}
}

/** Remember a choice for the account (it is already applied to this browser). */
function remember(patch: SettingsPatch): Promise<unknown> {
	const id = userId;
	if (id === null) return Promise.resolve(); // signed out: this browser only
	queue = queue.then(async () => {
		const settings = await send(id, patch);
		if (settings && userId === id) account.settings = settings;
	});
	return queue;
}

export function chooseLanguage(next: Locale | null): Promise<unknown> {
	setLanguage(next);
	return remember({ ui_language: next ?? 'system' });
}

export function chooseAppearance(preference: ThemePreference): Promise<unknown> {
	setThemePreference(preference);
	return remember({ appearance: preference });
}

export function chooseTranslationTarget(language: string): Promise<unknown> {
	saveTargetLanguage(safeStorage(), language);
	return remember({ translation_target: language });
}

export function chooseDictionaries(languages: string[]): Promise<unknown> {
	if (account.settings) account.settings = { ...account.settings, dictionaries: languages };
	return remember({ dictionaries: languages });
}

/**
 * Finish (or skip) the first-login setup, saving `choices` with it. Unlike the other choices a
 * failure is thrown: the screen stays until the server knows.
 */
export async function finishSetup(choices: SettingsPatch = {}): Promise<void> {
	const settings = await updateSettings({ ...choices, setup_done: true });
	account.settings = settings;
}
