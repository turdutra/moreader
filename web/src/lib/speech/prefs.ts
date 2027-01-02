// Voice and speed of read-aloud, remembered per browser (localStorage). Pure.
import { baseLanguage } from '../dictionary/language';

export const SPEECH_RATES = [0.75, 1, 1.25, 1.5, 1.75, 2] as const;

export interface SpeechPrefs {
	rate: number;
	/**
	 * The voice chosen last: a browser voice's `voiceURI`, or `server:<id>`; empty means the
	 * browser's default for the book. It stands for languages without a choice of their own.
	 */
	voice: string;
	/** The choice by language of the book. */
	voices: Record<string, string>;
}

const SERVER = 'server:';

export function serverChoice(id: string): string {
	return SERVER + id;
}

/** The id of the server voice a choice names, or null for a browser voice. */
export function serverVoiceId(choice: string): string | null {
	return choice.startsWith(SERVER) ? choice.slice(SERVER.length) : null;
}

export function savedVoice(prefs: SpeechPrefs, language: string | null): string {
	return prefs.voices[baseLanguage(language) ?? ''] ?? prefs.voice;
}

/** The change that keeps `voice` for books in `language`. */
export function withVoice(
	prefs: SpeechPrefs,
	language: string | null,
	voice: string
): Partial<SpeechPrefs> {
	const key = baseLanguage(language) ?? '';
	return {
		// A server voice is never carried over to another language.
		voice: serverVoiceId(voice) === null ? voice : prefs.voice,
		voices: { ...prefs.voices, [key]: voice }
	};
}

/** The server's voices for the book: those of its language and those that say none. */
export function serverVoicesFor<V extends { language: string }>(
	voices: readonly V[],
	language: string | null
): V[] {
	const wanted = baseLanguage(language);
	return voices.filter((v) => !wanted || !v.language || baseLanguage(v.language) === wanted);
}

const KEY = 'moreader.reader.speech';

export function normalizeSpeechPrefs(raw: unknown): SpeechPrefs {
	const o = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<string, unknown>;
	return {
		rate: (SPEECH_RATES as readonly unknown[]).includes(o.rate) ? (o.rate as number) : 1,
		voice: typeof o.voice === 'string' ? o.voice : '',
		voices: Object.fromEntries(
			Object.entries(
				typeof o.voices === 'object' && o.voices !== null ? o.voices : ({} as object)
			).filter((entry): entry is [string, string] => typeof entry[1] === 'string')
		)
	};
}

export function loadSpeechPrefs(storage: Pick<Storage, 'getItem'> | null): SpeechPrefs {
	try {
		return normalizeSpeechPrefs(JSON.parse(storage?.getItem(KEY) ?? 'null'));
	} catch {
		return normalizeSpeechPrefs(null);
	}
}

export function saveSpeechPrefs(
	storage: Pick<Storage, 'setItem'> | null,
	prefs: SpeechPrefs
): void {
	try {
		storage?.setItem(KEY, JSON.stringify(prefs));
	} catch {
		// private mode: the choice lasts for this visit
	}
}

export interface VoiceLike {
	voiceURI: string;
	name: string;
	lang: string;
	default?: boolean;
}

/** The voices of the book's language; all of them when none matches (or it is unknown). */
export function voicesFor<V extends VoiceLike>(voices: readonly V[], language: string | null): V[] {
	const wanted = baseLanguage(language);
	const matching = wanted
		? voices.filter((v) => baseLanguage(v.lang.replace('_', '-')) === wanted)
		: [];
	return matching.length > 0 ? matching : [...voices];
}

/** The voice to use: the saved one if it fits the language, else the best of the language. */
export function pickVoice<V extends VoiceLike>(
	voices: readonly V[],
	language: string | null,
	saved: string
): V | null {
	const fitting = voicesFor(voices, language);
	return (
		fitting.find((v) => v.voiceURI === saved) ??
		fitting.find((v) => v.default) ??
		fitting[0] ??
		null
	);
}
