// The genres and tags of a book (ADR 0036): what its page shows first and what a correction sends.
// Pure.
import type { WorkEdit } from '../api/metadata';
import { MAX_GENRES } from './genres';

export const FIRST_TERMS = 3;
export const MAX_TAGS = 15;
export const MAX_TAG_LENGTH = 60;

export interface Term {
	kind: 'genre' | 'tag';
	value: string;
}

/** Genres first, then tags. */
export const termsOf = (genres: readonly string[], tags: readonly string[]): Term[] => [
	...genres.map((value) => ({ kind: 'genre' as const, value })),
	...tags.map((value) => ({ kind: 'tag' as const, value }))
];

/** The tags with `text` added; unchanged when empty, there already or the list is full. */
export function withTag(tags: readonly string[], text: string): string[] {
	const tag = text.trim().slice(0, MAX_TAG_LENGTH);
	const there = tags.some((x) => x.toLowerCase() === tag.toLowerCase());
	return tag === '' || there || tags.length >= MAX_TAGS ? [...tags] : [...tags, tag];
}

export const genreLimit = (chosen: readonly string[]): boolean => chosen.length >= MAX_GENRES;

const same = (a: readonly string[], b: readonly string[]) =>
	JSON.stringify([...a].sort()) === JSON.stringify([...b].sort());

/** Only what was changed (a field that is sent is locked); null when nothing was. */
export function termsEdit(
	before: { genres: readonly string[]; tags: readonly string[] },
	after: { genres: string[]; tags: string[] }
): WorkEdit | null {
	const edit: WorkEdit = {};
	if (!same(before.genres, after.genres)) edit.genres = after.genres;
	if (!same(before.tags, after.tags)) edit.tags = after.tags;
	return Object.keys(edit).length > 0 ? edit : null;
}

/** Back to what was found, for both. */
export const AS_FOUND: WorkEdit = { unlock: ['genres', 'tags'] };
