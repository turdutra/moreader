// The language of the web client (i18n/README.md). `t()` reads reactive state, so templates and
// `$derived` follow a change at once. Do not keep its results in module constants: call it where
// the text is used.
import { detectLocale, format, isLocale, type Locale, type Params } from './format';
import { en, messages, type MessageArgs, type MessageKey } from './messages';

export type { Locale, MessageKey };

/** Each language under its own name, so that it can be found by whoever reads it. */
export const LANGUAGES: readonly { code: Locale; name: string }[] = [
	{ code: 'en', name: 'English' },
	{ code: 'pt-BR', name: 'Português (Brasil)' }
];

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

function apply(): void {
	if (globalThis.document?.documentElement) globalThis.document.documentElement.lang = current;
}
apply();

/** The language in use. */
export function locale(): Locale {
	return current;
}

/** What the user picked: `null` follows the browser. */
export function languageChoice(): Locale | null {
	return choice;
}

export function setLanguage(next: Locale | null): void {
	choice = next;
	current = detectLocale(next, browserLanguages());
	apply();
	try {
		if (next === null) globalThis.localStorage?.removeItem(STORAGE_KEY);
		else globalThis.localStorage?.setItem(STORAGE_KEY, next);
	} catch {
		// Private mode: the choice lasts until the page is closed.
	}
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
	return format(messages[current][key], (args as Params[])[0]);
}

export function hasMessage(key: string): key is MessageKey {
	return Object.hasOwn(en, key);
}

/**
 * The text for an error of the server: ours for a code we know (`common.serverError.*`), else
 * what the server said (English).
 */
export function serverErrorText(code: string, detail: string): string {
	const key = `common.serverError.${code}`;
	return hasMessage(key) ? format(messages[current][key], { detail }) : detail;
}
