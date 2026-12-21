import { describe, expect, it } from 'vitest';
import { findMatches, fromFoliate, stepIndex, type SearchUpdate } from './results';
import { runSearch, type SearchProgress } from './run';

describe('search results', () => {
	it('maps what foliate finds', () => {
		expect(
			fromFoliate({
				label: ' Chapter I ',
				subitems: [{ cfi: 'epubcfi(/6/4!/4)', excerpt: { pre: 'a ', match: 'cat', post: ' sat' } }]
			})
		).toEqual({
			hits: [
				{ place: 'Chapter I', before: 'a ', match: 'cat', after: ' sat', cfi: 'epubcfi(/6/4!/4)' }
			]
		});
		expect(fromFoliate({ progress: 0.5 })).toEqual({ progress: 0.5 });
		expect(fromFoliate('done')).toBeNull();
	});

	it('finds matches on a PDF page ignoring case, accents and line breaks', () => {
		const text = 'The Café is\nopen. A cafe\nopen late.';
		const hits = findMatches(text, 'cafe open', 3);
		expect(hits).toHaveLength(1);
		expect(hits[0]).toMatchObject({ place: 'Page 3', page: 3, match: 'cafe open' });
		expect(findMatches(text, 'CAFÉ', 1).map((h) => h.match)).toEqual(['Café', 'cafe']);
		expect(findMatches(text, '   ', 1)).toEqual([]);
		expect(findMatches(text, 'tea', 1)).toEqual([]);
	});

	it('walks round the results', () => {
		expect(stepIndex(-1, 1, 3)).toBe(0);
		expect(stepIndex(-1, -1, 3)).toBe(2);
		expect(stepIndex(2, 1, 3)).toBe(0);
		expect(stepIndex(0, -1, 3)).toBe(2);
		expect(stepIndex(0, 1, 0)).toBe(-1);
	});

	const hit = { place: '', before: '', match: 'x', after: '' };

	it('stops at the limit and at a cancel, ending the search', async () => {
		let ended = false;
		let asked = 0;
		async function* endless(): AsyncGenerator<SearchUpdate> {
			try {
				for (;;) {
					asked += 1;
					yield { hits: [hit, hit], progress: 0.1 };
				}
			} finally {
				ended = true;
			}
		}
		const states: SearchProgress[] = [];
		await runSearch(endless(), new AbortController().signal, (s) => states.push(s), 5);
		expect(states.at(-1)).toMatchObject({ full: true });
		expect(states.at(-1)?.hits).toHaveLength(5);
		expect(ended).toBe(true);
		expect(asked).toBe(3);

		ended = false;
		asked = 0;
		const controller = new AbortController();
		await runSearch(endless(), controller.signal, () => controller.abort());
		expect(ended).toBe(true);
		expect(asked).toBe(2);
	});

	it('reports the end of a search', async () => {
		async function* one(): AsyncGenerator<SearchUpdate> {
			yield { progress: 0.5 };
			yield { hits: [hit] };
		}
		const states: SearchProgress[] = [];
		await runSearch(one(), new AbortController().signal, (s) => states.push(s));
		expect(states.at(-1)).toEqual({ hits: [hit], progress: 1, full: false });
	});
});
