// What the selection popup knows about the selected words: the dictionary entries and the machine
// translation of exactly the selection (ADR 0007, no whole sentence). It follows the selection
// with a short delay, and an answer for an older selection is never shown. Pure (timers and
// requests are handed in).
import type { DictionaryInfo, TranslateRequest } from '../api/reader2';
import { errorMessage } from '../format';
import { normalizeLookup, type DictEntry } from './entries';
import { baseLanguage } from './language';

/** Longer selections are not words or phrases to look up. */
export const MAX_LOOKUP_CHARS = 200;
/** The server's limit for a translation. */
export const MAX_TRANSLATE_CHARS = 1000;
export const LOOKUP_DELAY_MS = 350;

export type DictionaryState =
	| 'hidden' // no dictionaries on this server (an older one)
	| 'loading'
	| 'ready'
	| 'no-dictionary' // none built for the book's language
	| 'too-long'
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
	problem: string | null;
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
	delayMs?: number;
}

export const EMPTY_LOOKUP: LookupState = {
	text: '',
	source: '',
	target: '',
	dictionary: 'hidden',
	entries: [],
	translation: 'hidden',
	translated: '',
	problem: null
};

/** The selection as it is looked up: one line, no surrounding punctuation. */
export function lookupText(selection: string): string {
	return selection
		.replace(/­/g, '')
		.replace(/\s+/g, ' ')
		.trim()
		.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, '');
}

export function createLookup(deps: LookupDeps) {
	let state = EMPTY_LOOKUP;
	let run = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;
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
			if (mine === run) set({ dictionary: 'error', problem: errorMessage(e) });
		}
	}

	async function translate(mine: number, q: string, source: string, target: string) {
		try {
			const translated = await deps.translateText({ text: q, source, target });
			if (mine === run) set({ translation: 'ready', translated });
		} catch (e) {
			if (mine === run) set({ translation: 'error', problem: errorMessage(e) });
		}
	}

	function clear(): void {
		run += 1;
		clearTimeout(timer);
		if (state !== EMPTY_LOOKUP) {
			state = EMPTY_LOOKUP;
			deps.onChange(state);
		}
	}

	return {
		/** The selection changed. `source` is the book's language, `target` the user's. */
		select(selection: string, source: string, target: string): void {
			const q = lookupText(selection);
			if (!deps.supported || q === '') return clear();
			if (q === state.text && source === state.source && target === state.target) return;
			run += 1;
			const mine = run;
			clearTimeout(timer);
			const lookUp = q.length <= MAX_LOOKUP_CHARS;
			const wantsTranslation = deps.translate && source !== target;
			set({
				text: q,
				source,
				target,
				entries: [],
				translated: '',
				problem: null,
				dictionary: lookUp ? 'loading' : 'too-long',
				translation: !wantsTranslation
					? 'hidden'
					: q.length <= MAX_TRANSLATE_CHARS
						? 'loading'
						: 'too-long'
			});
			timer = setTimeout(() => {
				if (lookUp) void define(mine, q, source, target);
				if (wantsTranslation && q.length <= MAX_TRANSLATE_CHARS)
					void translate(mine, q, source, target);
			}, deps.delayMs ?? LOOKUP_DELAY_MS);
		},
		clear
	};
}
