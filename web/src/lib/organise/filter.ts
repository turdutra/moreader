// The filter builder's model and its JSON (ADR 0014). The server owns the language: this file
// writes `{"all": [...]}` / `{"any": [...]}` with the conditions below, reads such a filter back
// into rows, checks the obvious mistakes before a request is made, and puts the filter into the
// library page URL. Pure and tested; the real check is `POST /api/v1/filters/validate`.
import type { ItemKind } from '../api/works';

export type Match = 'all' | 'any';

export const KINDS: readonly { value: ItemKind; label: string }[] = [
	{ value: 'epub', label: 'EPUB' },
	{ value: 'pdf', label: 'PDF' },
	{ value: 'audio', label: 'Audiobook' },
	{ value: 'comic', label: 'Comic or manga' },
	{ value: 'mobi', label: 'MOBI / AZW3' },
	{ value: 'fb2', label: 'FB2' }
];

export type ReadStatusValue = 'unread' | 'want' | 'reading' | 'finished' | 'abandoned';
export const READ_STATUSES: readonly { value: ReadStatusValue; label: string }[] = [
	{ value: 'unread', label: 'Unread' },
	{ value: 'want', label: 'Want to read' },
	{ value: 'reading', label: 'Reading' },
	{ value: 'finished', label: 'Finished' },
	{ value: 'abandoned', label: 'Abandoned' }
];

export type TextField = 'author' | 'narrator' | 'series' | 'genre' | 'tag' | 'language' | 'text';
export type DateField = 'finished_on' | 'added_at';
export type AgeMode = 'exact' | 'max' | 'unrated';
export type RatingMode = 'range' | 'none';

export type Condition =
	| { field: 'kind'; values: ItemKind[] }
	| { field: 'library_id'; values: number[] }
	| { field: TextField; value: string }
	| { field: 'age_rating'; mode: AgeMode; value: string }
	| { field: 'read_status'; values: ReadStatusValue[] }
	/** `min` and `max` are half stars, 1 to 10. */
	| { field: 'rating'; mode: RatingMode; min: number | null; max: number | null }
	/** `YYYY-MM-DD`, empty for "no limit". */
	| { field: DateField; from: string; to: string }
	| { field: 'has_progress'; value: boolean }
	| { field: 'in_collection'; id: number | null };

export type FieldName = Condition['field'];

export interface FilterModel {
	match: Match;
	conditions: Condition[];
}

/** The fields in the order the "add a condition" menu lists them. */
export const FIELDS: readonly { field: FieldName; label: string }[] = [
	{ field: 'text', label: 'Title, subtitle or name contains' },
	{ field: 'kind', label: 'Format' },
	{ field: 'library_id', label: 'Library' },
	{ field: 'author', label: 'Author' },
	{ field: 'narrator', label: 'Narrator' },
	{ field: 'series', label: 'Series' },
	{ field: 'genre', label: 'Genre' },
	{ field: 'tag', label: 'Tag' },
	{ field: 'language', label: 'Language' },
	{ field: 'age_rating', label: 'Age rating' },
	{ field: 'read_status', label: 'My reading status' },
	{ field: 'rating', label: 'My rating' },
	{ field: 'finished_on', label: 'I finished it' },
	{ field: 'added_at', label: 'Added to the library' },
	{ field: 'has_progress', label: 'I have started it' },
	{ field: 'in_collection', label: 'In folder' }
];

export function fieldLabel(field: FieldName): string {
	return FIELDS.find((f) => f.field === field)?.label ?? field;
}

export const TEXT_FIELDS: readonly FieldName[] = [
	'author',
	'narrator',
	'series',
	'genre',
	'tag',
	'language',
	'text'
];

export const MAX_TEXT = 200;
const MAX_CONDITIONS = 50;

export function emptyModel(): FilterModel {
	return { match: 'all', conditions: [] };
}

/** A new, still empty condition of a field. */
export function newCondition(field: FieldName): Condition {
	switch (field) {
		case 'kind':
			return { field, values: [] };
		case 'library_id':
			return { field, values: [] };
		case 'read_status':
			return { field, values: [] };
		case 'age_rating':
			return { field, mode: 'max', value: '' };
		case 'rating':
			return { field, mode: 'range', min: null, max: null };
		case 'finished_on':
		case 'added_at':
			return { field, from: '', to: '' };
		case 'has_progress':
			return { field, value: true };
		case 'in_collection':
			return { field, id: null };
		default:
			return { field, value: '' };
	}
}

// --- model -> JSON ---

export type JsonFilter = Record<string, unknown>;

function oneOrList<T>(values: T[]): T | T[] {
	return values.length === 1 ? values[0] : values;
}

function conditionJson(c: Condition): JsonFilter {
	switch (c.field) {
		case 'kind':
		case 'library_id':
		case 'read_status':
			return { [c.field]: oneOrList(c.values as unknown[]) };
		case 'age_rating':
			if (c.mode === 'unrated') return { age_rating: 'unrated' };
			return { age_rating: c.mode === 'max' ? { max: c.value } : c.value };
		case 'rating': {
			if (c.mode === 'none') return { rating: 'none' };
			const range: Record<string, number> = {};
			if (c.min !== null) range.min = c.min;
			if (c.max !== null) range.max = c.max;
			return { rating: range };
		}
		case 'finished_on':
		case 'added_at': {
			const range: Record<string, string> = {};
			if (c.from !== '') range.from = c.from;
			if (c.to !== '') range.to = c.to;
			return { [c.field]: range };
		}
		case 'has_progress':
			return { has_progress: c.value };
		case 'in_collection':
			return { in_collection: c.id };
		default:
			return { [c.field]: c.value.trim() };
	}
}

/** The JSON the server takes, or `null` for a filter with no condition. */
export function toJson(model: FilterModel): JsonFilter | null {
	if (model.conditions.length === 0) return null;
	return { [model.match]: model.conditions.map(conditionJson) };
}

// --- JSON -> model ---

/** `model` is null (and `reason` says why) for a filter the builder cannot show. */
export interface ParseResult {
	model: FilterModel | null;
	reason: string;
}

interface CondResult {
	c: Condition | null;
	reason: string;
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function asList(value: unknown): unknown[] {
	return Array.isArray(value) ? value : [value];
}

const KIND_VALUES: readonly string[] = KINDS.map((k) => k.value);
const STATUS_VALUES: readonly string[] = READ_STATUSES.map((s) => s.value);

function bound(value: unknown): number | null | undefined {
	if (value === undefined || value === null) return null;
	return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}

function date(value: unknown): string | undefined {
	if (value === undefined || value === null) return '';
	return typeof value === 'string' ? value : undefined;
}

/** One condition object back into a row, or why the builder cannot show it. */
function parseCondition(raw: unknown): CondResult {
	if (!isRecord(raw)) return { c: null, reason: 'A condition is not an object.' };
	const keys = Object.keys(raw);
	if (keys.length !== 1) return { c: null, reason: 'A condition has more than one field.' };
	const field = keys[0];
	const value = raw[field];
	const bad = (why: string): CondResult => ({ c: null, reason: `${field}: ${why}` });
	switch (field) {
		case 'kind': {
			const values = asList(value);
			if (!values.every((v) => typeof v === 'string' && KIND_VALUES.includes(v)))
				return bad('unknown format.');
			return { c: { field, values: values as ItemKind[] }, reason: '' };
		}
		case 'library_id': {
			const values = asList(value);
			if (!values.every((v) => typeof v === 'number' && Number.isInteger(v)))
				return bad('not a library id.');
			return { c: { field, values: values as number[] }, reason: '' };
		}
		case 'read_status': {
			const values = asList(value);
			if (!values.every((v) => typeof v === 'string' && STATUS_VALUES.includes(v)))
				return bad('unknown status.');
			return { c: { field, values: values as ReadStatusValue[] }, reason: '' };
		}
		case 'author':
		case 'narrator':
		case 'series':
		case 'genre':
		case 'tag':
		case 'language':
		case 'text':
			if (typeof value !== 'string') return bad('the builder only shows names, not ids.');
			return { c: { field, value }, reason: '' };
		case 'age_rating':
			if (value === 'unrated') return { c: { field, mode: 'unrated', value: '' }, reason: '' };
			if (typeof value === 'string') return { c: { field, mode: 'exact', value }, reason: '' };
			if (isRecord(value) && typeof value.max === 'string' && Object.keys(value).length === 1)
				return { c: { field, mode: 'max', value: value.max }, reason: '' };
			return bad('not a rating.');
		case 'rating': {
			if (value === 'none') return { c: { field, mode: 'none', min: null, max: null }, reason: '' };
			if (!isRecord(value)) return bad('not a range.');
			const min = bound(value.min);
			const max = bound(value.max);
			if (min === undefined || max === undefined) return bad('not a number.');
			return { c: { field, mode: 'range', min, max }, reason: '' };
		}
		case 'finished_on':
		case 'added_at': {
			if (!isRecord(value)) return bad('not a date range.');
			const from = date(value.from);
			const to = date(value.to);
			if (from === undefined || to === undefined) return bad('not a date.');
			return { c: { field, from, to }, reason: '' };
		}
		case 'has_progress':
			if (typeof value !== 'boolean') return bad('not true or false.');
			return { c: { field, value }, reason: '' };
		case 'in_collection':
			if (typeof value !== 'number' || !Number.isInteger(value)) return bad('not a folder id.');
			return { c: { field, id: value }, reason: '' };
		default:
			return { c: null, reason: `Unknown field "${field}".` };
	}
}

/**
 * A filter as the server stores it, back into rows. Filters the rows cannot show (groups inside
 * groups, ids instead of names) give `ok: false`: the builder then offers the JSON text.
 */
export function parseFilter(json: unknown): ParseResult {
	const no = (reason: string): ParseResult => ({ model: null, reason });
	if (!isRecord(json)) return no('The filter is not an object.');
	const keys = Object.keys(json);
	if (keys.length !== 1) return no('The filter must have one key.');
	const key = keys[0];
	if (key !== 'all' && key !== 'any') {
		// A bare condition at the top: the same as an `all` of one.
		const single = parseCondition(json);
		return single.c
			? { model: { match: 'all', conditions: [single.c] }, reason: '' }
			: no(single.reason);
	}
	const list = json[key];
	if (!Array.isArray(list)) return no(`"${key}" must be a list.`);
	const conditions: Condition[] = [];
	for (const raw of list) {
		if (isRecord(raw) && ('all' in raw || 'any' in raw))
			return no('Groups inside groups are not shown by the builder.');
		const parsed = parseCondition(raw);
		if (!parsed.c) return no(parsed.reason);
		conditions.push(parsed.c);
	}
	return { model: { match: key, conditions }, reason: '' };
}

/** Parse filter text (JSON). */
export function parseFilterText(text: string): ParseResult {
	try {
		return parseFilter(JSON.parse(text));
	} catch {
		return { model: null, reason: 'That is not valid JSON.' };
	}
}

// --- the library page URL (`?filter=`) ---

/** The `filter` parameter for a model, or `null` when there is nothing to filter. */
export function filterParam(model: FilterModel): string | null {
	const json = toJson(model);
	return json === null ? null : JSON.stringify(json);
}

/** The model of a `?filter=` value, or `null` if it is absent or not a filter the builder reads. */
export function modelFromParam(text: string | null | undefined): FilterModel | null {
	if (!text) return null;
	return parseFilterText(text).model;
}

// --- "Needs review" (admins) ---

const NEEDS_REVIEW = { match_state: 'needs_review' } as const;

/**
 * The `filter` to send for the library page: the custom filter, and with `review` only the books
 * whose metadata needs a person.
 */
export function withNeedsReview(filter: string | null, review: boolean): string | undefined {
	if (!review) return filter ?? undefined;
	if (!filter) return JSON.stringify(NEEDS_REVIEW);
	let custom: unknown;
	try {
		custom = JSON.parse(filter);
	} catch {
		return filter; // the server says what is wrong with it
	}
	return JSON.stringify({ all: [NEEDS_REVIEW, custom] });
}

// --- checks before a request ---

export interface Issue {
	/** Index of the condition, or `null` for the filter as a whole. */
	index: number | null;
	message: string;
}

const DATE_RE = /^\d{4}-\d{2}-\d{2}$/;

function validDate(text: string): boolean {
	if (!DATE_RE.test(text)) return false;
	const d = new Date(`${text}T00:00:00Z`);
	return !Number.isNaN(d.getTime()) && d.toISOString().slice(0, 10) === text;
}

function conditionIssue(c: Condition): string | null {
	switch (c.field) {
		case 'kind':
			return c.values.length === 0 ? 'Pick at least one format.' : null;
		case 'library_id':
			return c.values.length === 0 ? 'Pick at least one library.' : null;
		case 'read_status':
			return c.values.length === 0 ? 'Pick at least one status.' : null;
		case 'age_rating':
			return c.mode !== 'unrated' && c.value === '' ? 'Pick an age rating.' : null;
		case 'rating': {
			if (c.mode === 'none') return null;
			if (c.min === null && c.max === null) return 'Pick a lowest or a highest rating.';
			for (const v of [c.min, c.max])
				if (v !== null && (!Number.isInteger(v) || v < 1 || v > 10))
					return 'A rating is 0.5 to 5 stars.';
			if (c.min !== null && c.max !== null && c.min > c.max)
				return 'The lowest rating is above the highest.';
			return null;
		}
		case 'finished_on':
		case 'added_at': {
			if (c.from === '' && c.to === '') return 'Pick a start or an end date.';
			if ((c.from !== '' && !validDate(c.from)) || (c.to !== '' && !validDate(c.to)))
				return 'Dates look like 2026-01-31.';
			if (c.from !== '' && c.to !== '' && c.from > c.to) return 'The start date is after the end.';
			return null;
		}
		case 'has_progress':
			return null;
		case 'in_collection':
			return c.id === null ? 'Pick a folder.' : null;
		default: {
			const text = c.value.trim();
			if (text === '') return 'Type something to look for.';
			if ([...text].length > MAX_TEXT) return `At most ${MAX_TEXT} characters.`;
			return null;
		}
	}
}

/** Mistakes the browser can see itself, one per condition. */
export function validateModel(model: FilterModel): Issue[] {
	const issues: Issue[] = [];
	if (model.conditions.length > MAX_CONDITIONS)
		issues.push({ index: null, message: `At most ${MAX_CONDITIONS} conditions.` });
	model.conditions.forEach((c, index) => {
		const message = conditionIssue(c);
		if (message !== null) issues.push({ index, message });
	});
	return issues;
}

/**
 * Where a server message points: `all[2].kind` is condition 2. The server's own words come back
 * as the message; a path without an index (empty, `all`) is about the filter as a whole.
 */
export function locateIssue(path: string | null | undefined, message: string): Issue {
	const m = /^(?:all|any)\[(\d+)\]/.exec(path ?? '');
	return { index: m ? Number(m[1]) : null, message };
}

// --- a sentence for a filter ---

function list(values: string[]): string {
	return values.join(', ');
}

function stars(halfStars: number | null): string {
	return halfStars === null ? '' : `${halfStars / 2}`;
}

/** A condition as a short phrase: "Format: EPUB, PDF". Names in `lookup` stand for ids. */
export function describeCondition(
	c: Condition,
	lookup: { library?: (id: number) => string; folder?: (id: number) => string } = {}
): string {
	const label = fieldLabel(c.field);
	switch (c.field) {
		case 'kind':
			return `${label}: ${list(c.values.map((v) => KINDS.find((k) => k.value === v)?.label ?? v))}`;
		case 'library_id':
			return `${label}: ${list(c.values.map((id) => lookup.library?.(id) ?? `#${id}`))}`;
		case 'read_status':
			return `${label}: ${list(
				c.values.map((v) => READ_STATUSES.find((s) => s.value === v)?.label ?? v)
			)}`;
		case 'age_rating':
			if (c.mode === 'unrated') return `${label}: unrated`;
			return `${label}: ${c.mode === 'max' ? 'up to ' : ''}${c.value}`;
		case 'rating':
			if (c.mode === 'none') return `${label}: none`;
			if (c.min !== null && c.max !== null)
				return `${label}: ${stars(c.min)}–${stars(c.max)} stars`;
			return c.min !== null
				? `${label}: ${stars(c.min)} stars or more`
				: `${label}: ${stars(c.max)} stars or less`;
		case 'finished_on':
		case 'added_at':
			if (c.from && c.to) return `${label}: ${c.from} to ${c.to}`;
			return c.from ? `${label}: from ${c.from}` : `${label}: until ${c.to}`;
		case 'has_progress':
			return c.value ? label : `${label}: no`;
		case 'in_collection':
			return `${label}: ${c.id === null ? '?' : (lookup.folder?.(c.id) ?? `#${c.id}`)}`;
		default:
			return `${label}: ${c.value}`;
	}
}
