// What read-aloud says: the sentences of one block of foliate's SSML (its TTS module puts a
// `<mark>` at the start of each sentence), cut into pieces a speech engine copes with. Pure.

export interface Fragment {
	/** The SSML mark of the sentence (null for text before the first mark). */
	mark: string | null;
	text: string;
}

/** Longer utterances are cut off by some browsers' network voices. */
export const MAX_UTTERANCE = 220;

const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };

function decode(text: string): string {
	return text.replace(/&(#x[0-9a-f]+|#\d+|\w+);/gi, (whole, name: string) => {
		if (name[0] !== '#') return ENTITIES[name] ?? whole;
		const code =
			name[1] === 'x' || name[1] === 'X'
				? parseInt(name.slice(2), 16)
				: parseInt(name.slice(1), 10);
		return code <= 0x10ffff ? String.fromCodePoint(code) : whole;
	});
}

/** The sentences of a `<speak>` document, in order; empty ones are dropped. */
export function sentencesFromSsml(ssml: string): Fragment[] {
	const out: Fragment[] = [];
	let mark: string | null = null;
	let text = '';
	const push = () => {
		const said = text.replace(/\s+/g, ' ').trim();
		// Something to say: at least one letter or digit.
		if (/[\p{L}\p{N}]/u.test(said)) out.push({ mark, text: said });
		text = '';
	};
	const tokens = /<!\[CDATA\[([\s\S]*?)\]\]>|<mark\b[^>]*?\bname="([^"]*)"[^>]*>|<[^>]*>|[^<]+/g;
	for (const [token, cdata, name] of ssml.matchAll(tokens)) {
		if (cdata !== undefined) text += cdata;
		else if (name !== undefined) {
			push();
			mark = decode(name);
		} else if (/^<break\b/.test(token)) text += ' ';
		else if (token[0] !== '<') text += decode(token);
	}
	push();
	return out;
}

/** Cut a long sentence at punctuation, else at a space, into pieces of at most `max` characters. */
export function chunkText(text: string, max = MAX_UTTERANCE): string[] {
	const out: string[] = [];
	let rest = text.trim();
	while (rest.length > max) {
		const head = rest.slice(0, max + 1);
		const punctuation = Math.max(...[...'.!?;:,—、。，'].map((c) => head.lastIndexOf(c, max - 1)));
		const space = head.lastIndexOf(' ');
		const cut = punctuation > max / 3 ? punctuation + 1 : space > 0 ? space : max;
		out.push(rest.slice(0, cut).trim());
		rest = rest.slice(cut).trim();
	}
	if (rest) out.push(rest);
	return out;
}
