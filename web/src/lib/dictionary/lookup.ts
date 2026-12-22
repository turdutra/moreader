// What the selection popup knows about the selected words: the dictionary entries and the machine
// translation of exactly the selection (ADR 0007, no whole sentence). Nothing is asked until one
// of the two is wanted (ADR 0020), and an answer for an older selection is never shown. Pure
// (requests are handed in).
import type { DictionaryInfo, TranslateRequest } from '../api/reader2';
import { errorMessage } from '../format';
import { normalizeLookup, type DictEntry } from './entries';
import { baseLanguage } from './language';

/** "Look up" is for a word or a short expression (ADR 0020). */
export const MAX_LOOKUP_WORDS = 3;
/** The same limit for a language written without spaces between words. */
export const MAX_LOOKUP_UNSPACED_CHARS = 8;
const UNSPACED_LANGUAGES = ['ja', 'zh', 'yue', 'th', 'lo', 'km', 'my'];
/** Such a language quoted in another book, or in a book that does not say its language. */
const UNSPACED_LETTERS =
	/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/gu;
/** The server's limit for a lookup. */
const MAX_LOOKUP_CHARS = 200;
/** The server's limit for a translation. */
export const MAX_TRANSLATE_CHARS = 1000;

/** The two things that can be asked about a selection. */
export type LookupPart = 'dictionary' | 'translation';

export type DictionaryState =
	| 'hidden' // not asked, or no dictionaries on this server (an older one)
	| 'loading'
	| 'ready'
	| 'no-dictionary' // none built for the book's language
	| 'error';

export type TranslationState = 'hidden' | 'loading' | 'ready' | 'too-long' | 'error';

export interface LookupState {
	/** The selection the rest is about ('' when there is none). */
	text: string;
	source: string;
	target: string;
	dictionary: DictionaryState;
	entries: DictEntry[];
	translation: TranslationState;
	translated: string;
	/** Why the dictionary or the translation failed. */
	dictionaryProblem: string | null;
	translationProblem: string | null;
}

export interface LookupDeps {
	/** False on a server without ADR 0020: nothing is asked. */
	supported: boolean;
	/** `info.features.translate`. */
	translate: boolean;
	dictionaries(): Promise<DictionaryInfo[]>;
	lookup(lang: string, q: string, target: string): Promise<unknown>;
	translateText(body: TranslateRequest): Promise<string>;
	onChange(state: LookupState): void;
}

export const EMPTY_LOOKUP: LookupState = {
	text: '',
	source: '',
	target: '',
	dictionary: 'hidden',
	entries: [],
	translation: 'hidden',
	translated: '',
	dictionaryProblem: null,
	translationProblem: null
};

/** The selection as it is looked up: one line, no surrounding punctuation. */
export function lookupText(selection: string): string {
	return selection
		.replace(/­/g, '')
		.replace(/\s+/g, ' ')
		.trim()
		.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, '');
}

/**
 * Is the selection short enough to look up? Words are split as the dictionary splits them (also at
 * dashes, not at hyphens), and punctuation alone is no word.
 */
export function canDefine(selection: string, source: string): boolean {
	const q = lookupText(selection);
	if (q === '' || q.length > MAX_LOOKUP_CHARS) return false;
	const words = q.split(/[\s\p{Cc}–—…]+/u).filter((w) => /[\p{L}\p{N}]/u.test(w));
	const letters = [...words.join('')];
	const unspaced = q.match(UNSPACED_LETTERS)?.length ?? 0;
	if (UNSPACED_LANGUAGES.includes(source) || unspaced * 2 > letters.length)
		return letters.length <= MAX_LOOKUP_UNSPACED_CHARS;
	return words.length <= MAX_LOOKUP_WORDS;
}

export function createLookup(deps: LookupDeps) {
	let state = EMPTY_LOOKUP;
	let run = 0;
	let installed: Promise<string[] | null> | null = null;

	function set(patch: Partial<LookupState>): void {
		state = { ...state, ...patch };
		deps.onChange(state);
	}

	/** The languages with a dictionary; null when the server has no such route. */
	function languages(): Promise<string[] | null> {
		installed ??= deps.dictionaries().then(
			(all) => all.map((d) => baseLanguage(d.lang) ?? d.lang),
			(error: unknown) => {
				if ((error as { status?: number } | null)?.status === 404) return null;
				installed = null; // a passing failure: ask again next time
				throw error;
			}
		);
		return installed;
	}

	async function define(mine: number, q: string, source: string, target: string): Promise<void> {
		try {
			const known = await languages();
			if (mine !== run) return;
			if (known === null) return set({ dictionary: 'hidden' });
			if (!known.includes(source)) return set({ dictionary: 'no-dictionary' });
			const entries = normalizeLookup(await deps.lookup(source, q, target));
			if (mine === run) set({ dictionary: 'ready', entries });
		} catch (e) {
			if (mine === run) set({ dictionary: 'error', dictionaryProblem: errorMessage(e) });
		}
	}

	async function translate(mine: number, q: string, source: string, target: string) {
		try {
			const translated = await deps.translateText({ text: q, source, target });
			if (mine === run) set({ translation: 'ready', translated });
		} catch (e) {
			if (mine === run) set({ translation: 'error', translationProblem: errorMessage(e) });
		}
	}

	function clear(): void {
		run += 1;
		if (state !== EMPTY_LOOKUP) {
			state = EMPTY_LOOKUP;
			deps.onChange(state);
		}
	}

	return {
		/**
		 * One of the two was asked for. `source` is the book's language, `target` the user's.
		 * What is already there, or on its way, is not asked again.
		 */
		ask(part: LookupPart, selection: string, source: string, target: string): void {
			const q = lookupText(selection);
			if (!deps.supported || q === '') return clear();
			if (q !== state.text || source !== state.source || target !== state.target) {
				run += 1;
				set({ ...EMPTY_LOOKUP, text: q, source, target });
			}
			if (state[part] !== 'hidden' && state[part] !== 'error') return;
			if (part === 'dictionary') {
				if (!canDefine(q, source)) return;
				set({ dictionary: 'loading', dictionaryProblem: null });
				void define(run, q, source, target);
			} else {
				if (!deps.translate || source === target) return;
				if (q.length > MAX_TRANSLATE_CHARS) return set({ translation: 'too-long' });
				set({ translation: 'loading', translationProblem: null });
				void translate(run, q, source, target);
			}
		},
		clear
	};
}
