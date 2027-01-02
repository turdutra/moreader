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
import { storeDefault, storeDefaultSort, type StoredFilter } from './library/filters';
import { isLocale } from './i18n/format';
import { languageChoice, setLanguage, type Locale } from './i18n/index.svelte';
import { setThemePreference, theme } from './theme.svelte';
import { normalizePreference, type ThemePreference } from './theme';

export const account = $state<{ settings: AccountSettings | null }>({ settings: null });

const PENDING_KEY = 'moreader.account.pending';
/** The id of whoever is signed in with this browser: all its tabs share one session. */
const SIGNED_IN_KEY = 'moreader.account.signedIn';
const ORIGINALS_KEY = 'moreader.welcome.before';

/** The browser's own choices as they were before the first-login setup previewed others. */
interface Originals {
	language: Locale | null;
	appearance: ThemePreference;
}

let userId: number | null = null;
/** Changes are sent one after the other, in the order they were made. */
let queue: Promise<unknown> = Promise.resolve();
/** Numbers the changes: only the answer to the last one holds them all. */
let latest = 0;
let originals: Originals | null = null;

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

/** This browser's copy of the Library's defaults, for when the server cannot be asked. */
function keepLibraryDefaults(s: AccountSettings): void {
	if (userId === null) return;
	storeDefault(safeStorage(), userId, s.library_filter);
	storeDefaultSort(safeStorage(), userId, s.library_sort);
}

/** Put what the account chose on this browser. A value never chosen leaves the browser's own. */
export async function applyAccountSettings(s: AccountSettings): Promise<void> {
	const language = s.ui_language && setLanguage(isLocale(s.ui_language) ? s.ui_language : null);
	if (s.appearance) setThemePreference(s.appearance);
	if (s.translation_target) saveTargetLanguage(safeStorage(), s.translation_target);
	await language;
}

function signedInHere(): string | null {
	try {
		return safeStorage()?.getItem(SIGNED_IN_KEY) ?? null;
	} catch {
		return null;
	}
}

function rememberSignedIn(id: number | null): void {
	try {
		if (id !== null) safeStorage()?.setItem(SIGNED_IN_KEY, String(id));
		else safeStorage()?.removeItem(SIGNED_IN_KEY);
	} catch {
		// Private mode: the settings are asked for after the user, that is all.
	}
}

/**
 * Somebody else signed in, in another tab. The session of this browser is theirs now: what this page
 * sends would be written to their account.
 */
export function takenOver(): boolean {
	const now = signedInHere();
	return userId !== null && now !== null && now !== String(userId);
}

/**
 * Ask for the settings before it is known who is signed in, when somebody was the last time: one
 * trip to the server less before the first page. Null when nobody was, or when they did not come.
 */
export async function settingsAhead(): Promise<AccountSettings | null> {
	if (signedInHere() === null) return null;
	return getSettings().catch(() => null);
}

/**
 * Fetch and apply the settings of user `id`, unless they were fetched `ahead`. Never fails: without
 * them the app just goes on.
 */
export async function loadAccountSettings(
	id: number,
	ahead: Promise<AccountSettings | null> | null = null
): Promise<void> {
	userId = id;
	rememberSignedIn(id);
	try {
		const pending = loadPending(id);
		if (pending) await send(id, pending);
		// What was sent just now is not in an answer from before it.
		const settings = (!pending && (await ahead)) || (await getSettings());
		// What could still not be sent is newer than what the server has.
		account.settings = { ...settings, ...loadPending(id) } as AccountSettings;
		await applyAccountSettings(account.settings);
		keepLibraryDefaults(account.settings);
	} catch {
		account.settings = null;
	}
}

export function resetAccountSettings(): void {
	// Not when it was this page's session only that ended, and somebody else is signed in.
	if (!takenOver()) rememberSignedIn(null);
	userId = null;
	originals = null;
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

/** Send `patch` after the changes made before it; the answer, or null when it did not go. */
function enqueue(id: number, patch: SettingsPatch): Promise<AccountSettings | null> {
	const sent = queue.then(() => send(id, patch));
	queue = sent;
	return sent;
}

/** Remember a choice for the account (it is already applied to this browser). */
async function remember(patch: SettingsPatch): Promise<void> {
	const id = userId;
	if (id === null) return; // signed out: this browser only
	if (account.settings) account.settings = { ...account.settings, ...patch } as AccountSettings;
	const mine = ++latest;
	const settings = await enqueue(id, patch);
	// An older answer lacks the choices made since.
	if (settings && userId === id && mine === latest) account.settings = settings;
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
	return remember({ dictionaries: languages });
}

/** "Keep the words I look up" (ADR 0039). */
export function chooseKeepWords(keep: boolean): Promise<unknown> {
	return remember({ keep_words: keep });
}

/** The default Library filter; null for none. */
export function chooseLibraryFilter(filter: StoredFilter | null): Promise<unknown> {
	const id = userId;
	if (id !== null) storeDefault(safeStorage(), id, filter);
	return remember({ library_filter: filter });
}

/** The default Library sort; null for by title. */
export function chooseLibrarySort(sort: string | null): Promise<unknown> {
	const id = userId;
	if (id !== null) storeDefaultSort(safeStorage(), id, sort);
	return remember({ library_sort: sort });
}

/**
 * Finish (or skip) the first-login setup, saving `choices` with it. The setup never holds anyone
 * back: when the server cannot be told, it is done for this browser and the change is sent later.
 */
export async function finishSetup(choices: SettingsPatch = {}): Promise<void> {
	const id = userId;
	if (id === null) return;
	const patch = { ...choices, setup_done: true };
	const mine = ++latest;
	const settings = await enqueue(id, patch);
	if (userId !== id || mine !== latest || !account.settings) return;
	account.settings = settings ?? ({ ...account.settings, ...patch } as AccountSettings);
}

function storedOriginals(): (Originals & { user: number }) | null {
	try {
		const saved = JSON.parse(safeStorage()?.getItem(ORIGINALS_KEY) ?? 'null') as {
			user?: number;
			language?: unknown;
			appearance?: unknown;
		} | null;
		if (typeof saved?.user !== 'number') return null;
		return {
			user: saved.user,
			language: isLocale(saved.language) ? saved.language : null,
			appearance: normalizePreference(saved.appearance)
		};
	} catch {
		return null;
	}
}

/**
 * Called when the setup opens, before it previews anything. Kept in storage too: after a reload or
 * a closed tab the preview is what the browser holds, and "Skip" must still go back to this.
 */
export function keepSetupOriginals(): void {
	if (userId === null) return;
	const saved = storedOriginals();
	if (saved?.user === userId) {
		originals = { language: saved.language, appearance: saved.appearance };
		return;
	}
	originals = { language: languageChoice(), appearance: theme.preference };
	try {
		safeStorage()?.setItem(ORIGINALS_KEY, JSON.stringify({ user: userId, ...originals }));
	} catch {
		// Private mode: they last as long as the page.
	}
}

export function forgetSetupOriginals(): void {
	originals = null;
	try {
		safeStorage()?.removeItem(ORIGINALS_KEY);
	} catch {
		// Nothing was stored.
	}
}

/** Take back what the setup previewed. */
export function restoreSetupOriginals(): void {
	if (originals) {
		setLanguage(originals.language);
		setThemePreference(originals.appearance);
	}
	forgetSetupOriginals();
}
