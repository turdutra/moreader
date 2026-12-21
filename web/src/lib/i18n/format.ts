// The message syntax of i18n/README.md: `{name}` and one `{n, plural, one {# book} other {# books}}`.
// Pure (no state), so that it can be tested on its own.

export type Locale = 'en' | 'pt-BR';
export type Params = Record<string, string | number>;

const PLURAL = /^(\w+), plural,\s*one\s*\{([\s\S]*?)\}\s*other\s*\{([\s\S]*)\}$/;

/** The index of the `}` that closes the `{` at `from`, or -1. */
function closing(text: string, from: number): number {
	let depth = 0;
	for (let i = from; i < text.length; i++) {
		if (text[i] === '{') depth++;
		else if (text[i] === '}' && --depth === 0) return i;
	}
	return -1;
}

/**
 * Put the values into a message. Values are inserted as they are (a title with braces in it stays
 * a title). The singular form is used for exactly 1, also in Portuguese ("0 livros").
 */
export function format(message: string, params: Params = {}, count?: number): string {
	let out = '';
	for (let i = 0; i < message.length; i++) {
		const char = message[i];
		if (char === '#' && count !== undefined) {
			out += String(count);
			continue;
		}
		const end = char === '{' ? closing(message, i) : -1;
		if (end < 0) {
			out += char;
			continue;
		}
		const body = message.slice(i + 1, end);
		const plural = PLURAL.exec(body);
		if (plural) {
			const [, name, one, other] = plural;
			const n = Number(params[name]);
			out += format(n === 1 ? one : other, params, n);
		} else if (Object.hasOwn(params, body)) {
			out += String(params[body]);
		} else {
			out += message.slice(i, end + 1);
		}
		i = end;
	}
	return out;
}

/** The language for a tag such as `pt-PT` or `en-GB`; `null` for languages we do not have. */
export function localeOfTag(tag: string): Locale | null {
	const language = tag.toLowerCase().split(/[-_]/)[0];
	return language === 'pt' ? 'pt-BR' : language === 'en' ? 'en' : null;
}

export function isLocale(value: unknown): value is Locale {
	return value === 'en' || value === 'pt-BR';
}

/** The saved choice, else the first of the browser's languages that we have, else English. */
export function detectLocale(saved: unknown, preferred: readonly string[]): Locale {
	if (isLocale(saved)) return saved;
	for (const tag of preferred) {
		const locale = localeOfTag(tag);
		if (locale) return locale;
	}
	return 'en';
}
