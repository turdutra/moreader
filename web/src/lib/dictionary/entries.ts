// The answer of the dictionary lookup, checked and put in one shape. Pure.
//
// TODO(openapi): switch to generated types after the server merge. ADR 0020 gives the order
// ("the selection as a phrase first, then per word") but not the field names, so this reader
// accepts `{entries:[...]}` (each with `match: "phrase"|"word"`), a bare array, or
// `{phrase, words}`; anything it does not understand is left out.

export interface Sense {
	gloss: string;
	examples: string[];
}

export interface DictEntry {
	word: string;
	pos: string | null;
	match: 'phrase' | 'word';
	senses: Sense[];
	translations: string[];
}

const object = (v: unknown): Record<string, unknown> =>
	typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : {};

const list = (v: unknown): unknown[] => (Array.isArray(v) ? v : v ? [v] : []);

const text = (v: unknown): string => (typeof v === 'string' ? v.trim() : '');

/** Strings out of strings or `{text|word}` objects. */
const strings = (v: unknown): string[] =>
	list(v)
		.map((x) => text(x) || text(object(x).text) || text(object(x).word))
		.filter((s) => s !== '');

function sense(raw: unknown): Sense | null {
	if (typeof raw === 'string') return raw.trim() ? { gloss: raw.trim(), examples: [] } : null;
	const o = object(raw);
	const gloss = text(o.gloss) || strings(o.glosses).join('; ');
	return gloss ? { gloss, examples: strings(o.examples) } : null;
}

function entry(raw: unknown, fallback: 'phrase' | 'word'): DictEntry | null {
	const o = object(raw);
	const word = text(o.word) || text(o.lemma) || text(o.headword);
	if (!word) return null;
	const senses = list(o.senses ?? o.glosses)
		.map(sense)
		.filter((s) => s !== null);
	const translations = strings(o.translations);
	if (senses.length === 0 && translations.length === 0) return null;
	const match =
		o.match === 'phrase' || o.phrase === true ? 'phrase' : o.match === 'word' ? 'word' : fallback;
	return { word, pos: text(o.pos) || text(o.part_of_speech) || null, match, senses, translations };
}

/** The entries of an answer, those for the whole selection first (else in the server's order). */
export function normalizeLookup(body: unknown): DictEntry[] {
	const o = object(body);
	const raw: [unknown, 'phrase' | 'word'][] = Array.isArray(body)
		? body.map((e) => [e, 'word'])
		: [
				...list(o.phrase).map((e): [unknown, 'phrase'] => [e, 'phrase']),
				...list(o.entries).map((e): [unknown, 'word'] => [e, 'word']),
				// `words` may hold entries or `{word, entries}` groups.
				...list(o.words)
					.flatMap((w) => (object(w).entries ? list(object(w).entries) : [w]))
					.map((e): [unknown, 'word'] => [e, 'word'])
			];
	const entries = raw.map(([e, kind]) => entry(e, kind)).filter((e) => e !== null);
	return [
		...entries.filter((e) => e.match === 'phrase'),
		...entries.filter((e) => e.match === 'word')
	];
}
