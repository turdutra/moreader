// The language of the web client (i18n/README.md). `t()` reads reactive state, so templates and
// `$derived` follow a change at once. Do not keep its results in module constants: call it where
// the text is used.
import { detectLocale, format, isLocale, type Locale, type Params } from './format';
import type { MessageArgs, MessageKey } from './messages';

export type { Locale, MessageKey };

/** Each language under its own name, so that it can be found by whoever reads it. */
export const LANGUAGES: readonly { code: Locale; name: string }[] = [
	{ code: 'en', name: 'English' },
	{ code: 'pt-BR', name: 'Português (Brasil)' }
];

type Catalog = Record<MessageKey, string>;

/** A browser loads the texts of its own language only. */
const load: Record<Locale, () => Promise<{ default: Catalog }>> = {
	en: () => import('./messages/en'),
	'pt-BR': () => import('./messages/pt-BR')
};
const loaded: Partial<Record<Locale, Catalog>> = {};

const STORAGE_KEY = 'moreader.language';

function savedChoice(): Locale | null {
	try {
		const value = globalThis.localStorage?.getItem(STORAGE_KEY);
		return isLocale(value) ? value : null;
	} catch {
		return null;
	}
}

const browserLanguages = (): readonly string[] => globalThis.navigator?.languages ?? [];

const initialChoice = savedChoice();
// The saved choice is kept apart from the language in use: without one the browser decides.
let choice = $state<Locale | null>(initialChoice);
let current = $state<Locale>(detectLocale(initialChoice, browserLanguages()));
/** The texts of `current`. Empty until `languageReady`. */
let catalog = $state.raw({} as Catalog);
/** The language last asked for: one whose texts arrive later than the next choice is not shown. */
let wanted = current;

function show(next: Locale, texts: Catalog): void {
	loaded[next] = texts;
	if (wanted !== next) return;
	catalog = texts;
	current = next;
	if (globalThis.document?.documentElement) globalThis.document.documentElement.lang = next;
}

const fetchTexts = (next: Locale): Promise<void> =>
	load[next]().then((found) => show(next, found.default));

const first = fetchTexts(current);
// Whoever waits for it hears of a failure.
first.catch(() => {});

/** The texts are there: nothing may be drawn before (the root layout waits). */
export const languageReady = (): Promise<void> => first;

/** The language in use. */
export function locale(): Locale {
	return current;
}

/** What the user picked: `null` follows the browser. */
export function languageChoice(): Locale | null {
	return choice;
}

/**
 * Use another language: at once when its texts are here, else as soon as they are. Never fails: when
 * they cannot be loaded the page keeps the language it has, and the choice counts at the next start.
 */
export function setLanguage(next: Locale | null): Promise<void> {
	choice = next;
	wanted = detectLocale(next, browserLanguages());
	const texts = loaded[wanted];
	if (texts) show(wanted, texts);
	try {
		if (next === null) globalThis.localStorage?.removeItem(STORAGE_KEY);
		else globalThis.localStorage?.setItem(STORAGE_KEY, next);
	} catch {
		// Private mode: the choice lasts until the page is closed.
	}
	return texts ? Promise.resolve() : fetchTexts(wanted).catch(() => {});
}

/** The tag for `Intl`: the browser's own variety of the language in use (en-GB stays en-GB). */
export function intlLocale(): string {
	const own = browserLanguages().find((tag) => tag.toLowerCase().startsWith(current.slice(0, 2)));
	if (current === 'pt-BR') return 'pt-BR';
	return own ?? 'en-US';
}

type Args<K extends MessageKey> = K extends keyof MessageArgs
	? [Record<MessageArgs[K], string | number>]
	: [];

/** The message of `key` in the current language. */
export function t<K extends MessageKey>(key: K, ...args: Args<K>): string {
	return format(catalog[key], (args as Params[])[0]);
}

/** Every key there is: the same in each language. */
export const messageKeys = (): string[] => Object.keys(catalog);

export function hasMessage(key: string): key is MessageKey {
	return Object.hasOwn(catalog, key);
}

/**
 * The text for an error of the server: ours for a code we know (`common.serverError.*`), else
 * what the server said (English).
 */
export function serverErrorText(code: string, detail: string): string {
	const key = `common.serverError.${code}`;
	return hasMessage(key) ? format(catalog[key], { detail }) : detail;
}
