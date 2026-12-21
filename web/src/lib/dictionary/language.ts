// Language codes, and the user's target language for translations (kept per browser). Pure.

import { locale } from '../i18n/index.svelte';

/** `en-GB`, `eng` and `EN` are all `en`; null for no, unknown or multiple languages. */
export function baseLanguage(tag: unknown): string | null {
	if (typeof tag !== 'string' || tag.trim() === '') return null;
	let base: string;
	try {
		base = Intl.getCanonicalLocales(tag.trim().replace(/_/g, '-'))[0].split('-')[0];
	} catch {
		return null;
	}
	return ['und', 'mul', 'zxx', 'mis'].includes(base) ? null : base;
}

/** The languages offered as targets in Settings (the browser's own is added when missing). */
export const TARGET_LANGUAGES = [
	'ar',
	'cs',
	'da',
	'de',
	'el',
	'en',
	'es',
	'fi',
	'fr',
	'he',
	'hi',
	'hu',
	'id',
	'it',
	'ja',
	'ko',
	'nl',
	'no',
	'pl',
	'pt',
	'ro',
	'ru',
	'sv',
	'th',
	'tr',
	'uk',
	'vi',
	'zh'
];

const KEY = 'moreader.reading.targetLanguage';

export function browserLanguage(languages: readonly string[]): string {
	for (const tag of languages) {
		const base = baseLanguage(tag);
		if (base) return base;
	}
	return 'en';
}

export function loadTargetLanguage(
	storage: Pick<Storage, 'getItem'> | null,
	languages: readonly string[]
): string {
	try {
		return baseLanguage(storage?.getItem(KEY)) ?? browserLanguage(languages);
	} catch {
		return browserLanguage(languages);
	}
}

export function saveTargetLanguage(storage: Pick<Storage, 'setItem'> | null, lang: string): void {
	try {
		storage?.setItem(KEY, lang);
	} catch {
		// private mode: the choice lasts for this visit
	}
}

/** "Portuguese" for `pt`; the code itself when the browser has no name for it. */
export function languageName(code: string, tag: string = locale()): string {
	try {
		return new Intl.DisplayNames([tag], { type: 'language' }).of(code) ?? code;
	} catch {
		return code;
	}
}

/** `localStorage`, or null where it is missing, refused or not a working one. */
export function safeStorage(): Storage | null {
	try {
		return typeof localStorage?.getItem === 'function' ? localStorage : null;
	} catch {
		return null;
	}
}
