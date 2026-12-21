// Search inside the open book: the result list, what foliate-js finds turned into it, and the
// text matching used for PDF pages. Pure.

import { t } from '../i18n/index.svelte';

/** The list stops growing here: a search for "e" must not fill the memory. */
export const MAX_RESULTS = 500;

export interface SearchHit {
	/** The chapter, or "Page 3". */
	place: string;
	before: string;
	match: string;
	after: string;
	/** Where to jump: an EPUB CFI, or a PDF page (1-based) with the context to find it again. */
	cfi?: string;
	page?: number;
}

/** What a running search reports. */
export interface SearchUpdate {
	/** 0 to 1, when known. */
	progress?: number;
	hits?: SearchHit[];
}

/** One answer of foliate's `view.search()`. */
export type FoliateSearchResult =
	| 'done'
	| {
			progress?: number;
			label?: string;
			subitems?: { cfi: string; excerpt: { pre: string; match: string; post: string } }[];
	  };

export function fromFoliate(result: FoliateSearchResult): SearchUpdate | null {
	if (result === 'done') return null;
	if (result.subitems) {
		return {
			hits: result.subitems.map((s) => ({
				place: result.label?.trim() ?? '',
				before: s.excerpt.pre,
				match: s.excerpt.match,
				after: s.excerpt.post,
				cfi: s.cfi
			}))
		};
	}
	return typeof result.progress === 'number' ? { progress: result.progress } : null;
}

/** Lower case without accents, white space collapsed; `at[i]` is where character `i` came from. */
function fold(text: string) {
	let folded = '';
	const at: number[] = [];
	for (let i = 0; i < text.length; i += 1) {
		const c = /\s/.test(text[i]) ? ' ' : text[i].normalize('NFD').replace(/\p{M}/gu, '');
		if (c === ' ' && folded.endsWith(' ')) continue;
		for (const d of c.toLowerCase()) {
			folded += d;
			at.push(i);
		}
	}
	return { folded, at };
}

const CONTEXT = 50;

/** Every occurrence of `query` in the text of a page, ignoring case, accents and line breaks. */
export function findMatches(text: string, query: string, page: number): SearchHit[] {
	const needle = fold(query).folded.trim();
	if (needle === '') return [];
	const { folded, at } = fold(text);
	const hits: SearchHit[] = [];
	for (
		let i = folded.indexOf(needle);
		i !== -1 && hits.length < MAX_RESULTS;
		i = folded.indexOf(needle, i + needle.length)
	) {
		const start = at[i];
		const end = at[i + needle.length - 1] + 1;
		const flat = (s: string) => s.replace(/\s+/g, ' ');
		hits.push({
			place: t('common.page', { page }),
			before: flat(text.slice(Math.max(0, start - CONTEXT), start)),
			match: flat(text.slice(start, end)),
			after: flat(text.slice(end, end + CONTEXT)),
			page
		});
	}
	return hits;
}

/** The result `delta` steps from `current`, going round; -1 means none is chosen yet. */
export function stepIndex(current: number, delta: number, length: number): number {
	if (length <= 0) return -1;
	if (current < 0) return delta >= 0 ? 0 : length - 1;
	return (((current + delta) % length) + length) % length;
}
