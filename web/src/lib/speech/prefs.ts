// Voice and speed of read-aloud, remembered per browser (localStorage). Pure.
import { baseLanguage } from '../dictionary/language';

export const SPEECH_RATES = [0.75, 1, 1.25, 1.5, 1.75, 2] as const;

export interface SpeechPrefs {
	rate: number;
	/** `voiceURI` of the chosen voice; empty means the browser's default for the book. */
	voice: string;
}

const KEY = 'moreader.reader.speech';

export function normalizeSpeechPrefs(raw: unknown): SpeechPrefs {
	const o = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<string, unknown>;
	return {
		rate: (SPEECH_RATES as readonly unknown[]).includes(o.rate) ? (o.rate as number) : 1,
		voice: typeof o.voice === 'string' ? o.voice : ''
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
