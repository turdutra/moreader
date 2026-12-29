// The Library's Filter button (ADR 0023, amendment): what is chosen, how it is written in the URL,
// what it means to the server and which one applies. Within a group any choice matches, between
// groups all must. Pure.
import type { components } from '../api/schema';
import type { ItemKind } from '../api/works';
import { withNeedsReview } from '../organise/filter';

/** What a reader chooses between. The file format is named only where a file is chosen. */
export type FormatChoice = 'ebook' | 'audio' | 'comic';
export const FORMATS: readonly FormatChoice[] = ['ebook', 'audio', 'comic'];
/** What "Ebook" stands for. */
export const EBOOK_KINDS: readonly ItemKind[] = ['epub', 'pdf', 'mobi', 'fb2'];
const KINDS: readonly string[] = [...EBOOK_KINDS, 'audio', 'comic'];

/** The formats of these file kinds (or of choices already), each once, in the offered order. */
export function formatsOfKinds(kinds: readonly unknown[]): FormatChoice[] {
	const found = new Set(
		kinds.map((k) => ((EBOOK_KINDS as readonly unknown[]).includes(k) ? 'ebook' : k))
	);
	return FORMATS.filter((f) => found.has(f));
}

export const kindsOfFormats = (formats: readonly FormatChoice[]): ItemKind[] =>
	formats.flatMap((f) => (f === 'ebook' ? [...EBOOK_KINDS] : [f]));
export type StatusChoice = 'unread' | 'reading' | 'finished' | 'abandoned';
/** In the order they are offered: what is being read is asked for most. */
export const STATUSES: readonly StatusChoice[] = ['reading', 'unread', 'finished', 'abandoned'];

export interface LibraryFilters {
	formats: FormatChoice[];
	/** Shelf (folder) ids. */
	shelves: number[];
	/** Genre slugs. */
	genres: string[];
	/** Tags. */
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
		shelves: [],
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
		f.shelves.length +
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
			[...f.shelves].sort(),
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
	const known = (v: string) => v === 'ebook' || KINDS.includes(v);
	const formats = [...list(search.get('format'), known), ...(kind && known(kind) ? [kind] : [])];
	const ids = (v: string | null) => list(v, (x) => /^[1-9][0-9]{0,15}$/.test(x)).map(Number);
	const f: LibraryFilters = {
		formats: formatsOfKinds(formats),
		shelves: ids(search.get('shelf')),
		genres: list(search.get('genre'), (v) => /^[a-z0-9-]{1,64}$/.test(v)),
		// One parameter each: a tag may hold a comma.
		tags: [...new Set(search.getAll('tag'))]
			.filter((v) => v !== '' && v.length <= 200)
			.slice(0, MAX_LIST),
		statuses: list(search.get('status'), (v) =>
			(STATUSES as readonly string[]).includes(v)
		) as StatusChoice[],
		libraries: ids(search.get('library')),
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
		shelf: join(f.shelves),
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
	if (f.shelves.length > 0)
		parts.push({ in_collection: f.shelves.length === 1 ? f.shelves[0] : [...f.shelves] });
	if (f.formats.length > 0) {
		const kinds = kindsOfFormats(f.formats);
		parts.push({ kind: kinds.length === 1 ? kinds[0] : kinds });
	}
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

// --- a saved filter back into choices ---

type Part =
	| { field: 'shelves' | 'libraries'; values: number[] }
	| { field: 'formats'; values: FormatChoice[] }
	| { field: 'genres' | 'tags' | 'languages'; values: string[] }
	| { field: 'statuses'; values: StatusChoice[] }
	| { field: 'needsReview' };

const isRecord = (v: unknown): v is Record<string, unknown> =>
	typeof v === 'object' && v !== null && !Array.isArray(v);

const TEXT_GROUPS = { genre: 'genres', tag: 'tags', language: 'languages' } as const;

/** One condition as a choice of the dialog, or null when the dialog has no words for it. */
function readPart(raw: unknown): Part | null {
	if (!isRecord(raw) || Object.keys(raw).length !== 1) return null;
	const [key, value] = Object.entries(raw)[0];
	if (key === 'any') {
		// Several genres, tags or languages.
		if (!Array.isArray(value) || value.length === 0) return null;
		const parts = value.map(readPart);
		const field = parts[0]?.field;
		if (field !== 'genres' && field !== 'tags' && field !== 'languages') return null;
		if (!parts.every((p) => p?.field === field)) return null;
		return { field, values: parts.flatMap((p) => (p as { values: string[] }).values) };
	}
	const values = Array.isArray(value) ? value : [value];
	if (values.length === 0) return null;
	const all = <T>(keep: (v: unknown) => boolean): T[] | null =>
		values.every(keep) ? ([...new Set(values)] as T[]) : null;
	const text = () => all<string>((v) => typeof v === 'string' && v !== '');
	const ids = () => all<number>((v) => Number.isInteger(v) && (v as number) > 0);
	switch (key) {
		case 'kind':
			return all((v) => KINDS.includes(v as string))
				? { field: 'formats', values: formatsOfKinds(values) }
				: null;
		case 'in_collection':
		case 'library_id': {
			const found = ids();
			const field = key === 'in_collection' ? 'shelves' : 'libraries';
			return found ? { field, values: found } : null;
		}
		case 'genre':
		case 'tag':
		case 'language': {
			const found = text();
			return found ? { field: TEXT_GROUPS[key], values: found } : null;
		}
		case 'read_status': {
			// "Not started" is both: one of them alone would be widened.
			if (values.includes('unread') !== values.includes('want')) return null;
			const found = [...new Set(values.map((v) => (v === 'want' ? 'unread' : v)))];
			return found.every((v) => (STATUSES as readonly unknown[]).includes(v))
				? { field: 'statuses', values: found as StatusChoice[] }
				: null;
		}
		case 'match_state':
			return value === 'needs_review' ? { field: 'needsReview' } : null;
		default:
			return null;
	}
}

/**
 * A filter of the server (a saved filter) as the choices of the dialog; what it has no words for
 * stays as conditions ("More conditions").
 */
export function filtersFromJson(json: unknown): LibraryFilters {
	const f = emptyFilters();
	const grouped = isRecord(json) && Object.keys(json).length === 1 && Array.isArray(json.all);
	const parts = grouped ? (json.all as unknown[]) : [json];
	const taken = new Set<string>();
	const rest: unknown[] = [];
	for (const raw of parts) {
		const part = readPart(raw);
		// A second condition on the same field narrows further: it cannot join the first.
		if (!part || taken.has(part.field)) {
			if (raw !== null && raw !== undefined) rest.push(raw);
			continue;
		}
		taken.add(part.field);
		if (part.field === 'needsReview') f.needsReview = true;
		else Object.assign(f, { [part.field]: part.values });
	}
	if (rest.length > 0) f.custom = JSON.stringify(rest.length === 1 ? rest[0] : { all: rest });
	return f;
}

// --- the default ---

/** The account's `library_filter` (ADR 0026). */
export type StoredFilter = components['schemas']['LibraryFilter'];

/** Does the choice hold something a default cannot keep (builder conditions)? */
export const beyondDefault = (f: LibraryFilters): boolean => f.custom !== null;

/** Would making it the default keep nothing at all of a choice that is not empty? */
export const nothingToKeep = (f: LibraryFilters): boolean => !isEmpty(f) && toStored(f) === null;

/** Null (no default) for nothing chosen. Builder conditions are not kept. */
export function toStored(f: LibraryFilters): StoredFilter | null {
	const stored: StoredFilter = {
		formats: kindsOfFormats(f.formats),
		// Always sent: the server keeps what a change leaves out.
		shelves: f.shelves,
		tags: f.tags,
		genres: f.genres,
		// "Not started" is both on the server.
		statuses: f.statuses.flatMap((s) => (s === 'unread' ? ['unread', 'want'] : [s])),
		libraries: f.libraries,
		languages: f.languages,
		show_hidden: f.showHidden,
		needs_review: f.needsReview
	};
	return isEmpty({ ...f, custom: null }) ? null : stored;
}

export function fromStored(stored: unknown): LibraryFilters | null {
	if (typeof stored !== 'object' || stored === null) return null;
	const s = stored as StoredFilter;
	const strings = (v: unknown) =>
		Array.isArray(v) ? v.filter((x) => typeof x === 'string') : ([] as string[]);
	const numbers = (v: unknown) =>
		Array.isArray(v) ? v.filter((x) => Number.isInteger(x) && x > 0) : ([] as number[]);
	const f: LibraryFilters = {
		...emptyFilters(),
		formats: formatsOfKinds(strings(s.formats).filter((v) => KINDS.includes(v))),
		shelves: numbers(s.shelves),
		tags: strings(s.tags),
		genres: strings(s.genres),
		statuses: [...new Set(strings(s.statuses).map((v) => (v === 'want' ? 'unread' : v)))].filter(
			(v): v is StatusChoice => (STATUSES as readonly string[]).includes(v)
		),
		libraries: numbers(s.libraries),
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
