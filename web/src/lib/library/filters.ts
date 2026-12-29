// The Library's Filter button (ADR 0023, amendment): what is chosen, how it is written in the URL,
// what it means to the server and which one applies. Within a group any choice matches, between
// groups all must. Pure.
import type { components } from '../api/schema';
import type { ItemKind } from '../api/works';
import { withNeedsReview } from '../organise/filter';

export const FORMATS: readonly ItemKind[] = ['epub', 'pdf', 'audio', 'comic', 'mobi', 'fb2'];
export type StatusChoice = 'unread' | 'reading' | 'finished' | 'abandoned';
/** In the order they are offered: what is being read is asked for most. */
export const STATUSES: readonly StatusChoice[] = ['reading', 'unread', 'finished', 'abandoned'];

/** How many genres the Filter dialog lists before "Show all". */
export const FIRST_GENRES = 8;

/** The genres of most books, and the `kept` ones (ticked) whatever their number. */
export function firstGenres<T extends { slug: string; count: number }>(
	rows: readonly T[],
	kept: readonly string[]
): T[] {
	const most = [...rows].sort((a, b) => b.count - a.count);
	return most.filter((row, i) => i < FIRST_GENRES || kept.includes(row.slug));
}

export interface LibraryFilters {
	formats: ItemKind[];
	/** Genre slugs. */
	genres: string[];
	/** Tags, from a tap on one (never part of a default). */
	tags: string[];
	statuses: StatusChoice[];
	libraries: number[];
	languages: string[];
	showHidden: boolean;
	/** Those who may identify books: only the ones whose metadata needs a person. */
	needsReview: boolean;
	/** The conditions of the filter builder, as JSON text (never part of a default). */
	custom: string | null;
}

export function emptyFilters(): LibraryFilters {
	return {
		formats: [],
		genres: [],
		tags: [],
		statuses: [],
		libraries: [],
		languages: [],
		showHidden: false,
		needsReview: false,
		custom: null
	};
}

/** How many conditions of the builder `custom` holds (at least one when there is one). */
function customCount(custom: string | null): number {
	if (!custom) return 0;
	try {
		const parsed = JSON.parse(custom) as { all?: unknown[]; any?: unknown[] };
		return (parsed.all ?? parsed.any)?.length || 1;
	} catch {
		return 1;
	}
}

/** The number on the button: every choice that is on. */
export function filterCount(f: LibraryFilters): number {
	return (
		f.formats.length +
		f.genres.length +
		f.tags.length +
		f.statuses.length +
		f.libraries.length +
		f.languages.length +
		Number(f.showHidden) +
		Number(f.needsReview) +
		customCount(f.custom)
	);
}

export const isEmpty = (f: LibraryFilters): boolean => filterCount(f) === 0;

/** The same choices, whatever their order. */
export function sameFilters(a: LibraryFilters, b: LibraryFilters): boolean {
	const key = (f: LibraryFilters) =>
		JSON.stringify([
			[...f.formats].sort(),
			[...f.genres].sort(),
			[...f.tags].sort(),
			[...f.statuses].sort(),
			[...f.libraries].sort(),
			[...f.languages].sort(),
			f.showHidden,
			f.needsReview,
			f.custom
		]);
	return key(a) === key(b);
}

// --- the URL ---

interface Search {
	get(name: string): string | null;
	getAll(name: string): string[];
}

const MAX_FILTER_PARAM = 8000;
const MAX_LIST = 50;
const EBOOKS: readonly ItemKind[] = ['epub', 'mobi', 'fb2', 'pdf'];

function list(value: string | null, keep: (v: string) => boolean): string[] {
	if (!value) return [];
	return [...new Set(value.split(',').map((v) => v.trim()))]
		.filter((v) => v !== '' && keep(v))
		.slice(0, MAX_LIST);
}

/** A `?filter=` value that is a JSON object (the server checks what is in it), or null. */
function customText(value: string | null): string | null {
	if (value === null || value.length === 0 || value.length > MAX_FILTER_PARAM) return null;
	try {
		const parsed: unknown = JSON.parse(value);
		return typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed) ? value : null;
	} catch {
		return null;
	}
}

/**
 * The filters an address names, or null when it says nothing about them (then the applied ones or
 * the default hold). `?filters=none` says "no filter". The old `?kind=` of the chips still counts.
 */
export function parseFilters(search: Search): LibraryFilters | null {
	const kind = search.get('kind');
	const formats = new Set(
		list(search.get('format'), (v) => (FORMATS as readonly string[]).includes(v)) as ItemKind[]
	);
	if (kind === 'ebook') EBOOKS.forEach((k) => formats.add(k));
	else if (kind !== null && (FORMATS as readonly string[]).includes(kind))
		formats.add(kind as ItemKind);
	const f: LibraryFilters = {
		formats: [...formats],
		genres: list(search.get('genre'), (v) => /^[a-z0-9-]{1,64}$/.test(v)),
		// One parameter each: a tag may hold a comma.
		tags: [...new Set(search.getAll('tag'))]
			.filter((v) => v !== '' && v.length <= 200)
			.slice(0, MAX_LIST),
		statuses: list(search.get('status'), (v) =>
			(STATUSES as readonly string[]).includes(v)
		) as StatusChoice[],
		libraries: list(search.get('library'), (v) => /^[1-9][0-9]{0,15}$/.test(v)).map(Number),
		languages: list(search.get('lang'), (v) => /^[A-Za-z0-9-]{1,16}$/.test(v)),
		showHidden: search.get('hidden') === '1',
		needsReview: search.get('review') === '1',
		custom: customText(search.get('filter'))
	};
	return isEmpty(f) && search.get('filters') !== 'none' ? null : f;
}

/** The query parameters of filters. `markEmpty` writes "no filter" down (to beat a default). */
export function filterQuery(
	f: LibraryFilters,
	markEmpty = false
): Record<string, string | string[] | undefined> {
	const join = (values: (string | number)[]) => (values.length > 0 ? values.join(',') : undefined);
	return {
		format: join(f.formats),
		genre: join(f.genres),
		tag: f.tags.length > 0 ? f.tags : undefined,
		status: join(f.statuses),
		library: join(f.libraries),
		lang: join(f.languages),
		hidden: f.showHidden ? '1' : undefined,
		review: f.needsReview ? '1' : undefined,
		filter: f.custom ?? undefined,
		filters: markEmpty && isEmpty(f) ? 'none' : undefined
	};
}

/**
 * The filters in force: what the address says, else what was applied since the app was opened, else
 * the account's default.
 */
export function effectiveFilters(
	url: LibraryFilters | null,
	applied: LibraryFilters | null,
	fallback: LibraryFilters | null
): LibraryFilters {
	return url ?? applied ?? fallback ?? emptyFilters();
}

// --- what the server is asked ---

/** One value, or any of several. */
function anyOf(field: string, values: string[]): unknown {
	return values.length === 1
		? { [field]: values[0] }
		: { any: values.map((v) => ({ [field]: v })) };
}

/**
 * The filter JSON (ADR 0014) of the choices, after `first` (a series or folder to stay inside).
 * Null when nothing narrows. "Show hidden" is not part of it (`include_hidden`).
 */
export function filtersJson(f: LibraryFilters, first: unknown[] = []): unknown | null {
	const parts: unknown[] = [...first];
	if (f.formats.length > 0)
		parts.push({ kind: f.formats.length === 1 ? f.formats[0] : [...f.formats] });
	if (f.genres.length > 0) parts.push(anyOf('genre', f.genres));
	if (f.tags.length > 0) parts.push(anyOf('tag', f.tags));
	if (f.statuses.length > 0) {
		// "Not started" also means the books only wanted.
		const values = f.statuses.flatMap((s) => (s === 'unread' ? ['unread', 'want'] : [s]));
		parts.push({ read_status: values.length === 1 ? values[0] : values });
	}
	if (f.libraries.length > 0)
		parts.push({ library_id: f.libraries.length === 1 ? f.libraries[0] : [...f.libraries] });
	if (f.languages.length > 0) parts.push(anyOf('language', f.languages));
	const custom = withNeedsReview(f.custom, f.needsReview);
	if (custom !== undefined) {
		try {
			parts.push(JSON.parse(custom));
		} catch {
			// not JSON: parseFilters does not let one through
		}
	}
	if (parts.length === 0) return null;
	return parts.length === 1 && first.length === 0 ? parts[0] : { all: parts };
}

export function filtersText(f: LibraryFilters, first: unknown[] = []): string | undefined {
	const json = filtersJson(f, first);
	return json === null ? undefined : JSON.stringify(json);
}

// --- the default ---

/** The account's `library_filter` (ADR 0026). */
export type StoredFilter = components['schemas']['LibraryFilter'];

/** Does the choice hold something a default cannot keep (tags, builder conditions)? */
export const beyondDefault = (f: LibraryFilters): boolean => f.tags.length > 0 || f.custom !== null;

/** Would making it the default keep nothing at all of a choice that is not empty? */
export const nothingToKeep = (f: LibraryFilters): boolean => !isEmpty(f) && toStored(f) === null;

/** Null (no default) for nothing chosen. Tags and builder conditions are not kept. */
export function toStored(f: LibraryFilters): StoredFilter | null {
	const stored: StoredFilter = {
		formats: f.formats,
		genres: f.genres,
		// "Not started" is both on the server.
		statuses: f.statuses.flatMap((s) => (s === 'unread' ? ['unread', 'want'] : [s])),
		libraries: f.libraries,
		languages: f.languages,
		show_hidden: f.showHidden,
		needs_review: f.needsReview
	};
	return isEmpty({ ...f, tags: [], custom: null }) ? null : stored;
}

export function fromStored(stored: unknown): LibraryFilters | null {
	if (typeof stored !== 'object' || stored === null) return null;
	const s = stored as StoredFilter;
	const strings = (v: unknown) =>
		Array.isArray(v) ? v.filter((x) => typeof x === 'string') : ([] as string[]);
	const f: LibraryFilters = {
		...emptyFilters(),
		formats: strings(s.formats).filter((v): v is ItemKind =>
			(FORMATS as readonly string[]).includes(v)
		),
		genres: strings(s.genres),
		statuses: [...new Set(strings(s.statuses).map((v) => (v === 'want' ? 'unread' : v)))].filter(
			(v): v is StatusChoice => (STATUSES as readonly string[]).includes(v)
		),
		libraries: Array.isArray(s.libraries)
			? s.libraries.filter((x) => Number.isInteger(x) && x > 0)
			: [],
		languages: strings(s.languages),
		showHidden: s.show_hidden === true,
		needsReview: s.needs_review === true
	};
	return isEmpty(f) ? null : f;
}

const storageKey = (userId: number) => `moreader.library.filter.${userId}`;

/** The copy of the default for when the server cannot be asked. */
export function storeDefault(storage: Storage | null, userId: number, stored: unknown): void {
	try {
		if (stored) storage?.setItem(storageKey(userId), JSON.stringify(stored));
		else storage?.removeItem(storageKey(userId));
	} catch {
		// not kept
	}
}

export function loadDefault(storage: Storage | null, userId: number): unknown {
	try {
		return JSON.parse(storage?.getItem(storageKey(userId)) ?? 'null');
	} catch {
		return null;
	}
}

/**
 * A library address without its filters: where to come back to after a session ended, as the next
 * person to sign in may be someone else.
 */
export function withoutFilters(path: string): string {
	const url = new URL(path, 'http://x');
	if (!/^\/($|series\/|folders\/)/.test(url.pathname)) return path;
	const names = [...Object.keys(filterQuery(emptyFilters())), 'kind'];
	for (const name of names) url.searchParams.delete(name);
	return url.pathname + url.search;
}

const sortKey = (userId: number) => `moreader.library.sort.${userId}`;

export function storeDefaultSort(
	storage: Storage | null,
	userId: number,
	sort: string | null | undefined
): void {
	try {
		if (sort) storage?.setItem(sortKey(userId), sort);
		else storage?.removeItem(sortKey(userId));
	} catch {
		// not kept
	}
}

export function loadDefaultSort(storage: Storage | null, userId: number): string | null {
	try {
		return storage?.getItem(sortKey(userId)) ?? null;
	} catch {
		return null;
	}
}
