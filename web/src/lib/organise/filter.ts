// The filter builder's model and its JSON (ADR 0014). The server owns the language: this file
// writes `{"all": [...]}` / `{"any": [...]}` with the conditions below, reads such a filter back
// into rows, checks the obvious mistakes before a request is made, and puts the filter into the
// library page URL. Pure and tested; the real check is `POST /api/v1/filters/validate`.
import type { ItemKind } from '../api/works';
import { t, type MessageKey } from '../i18n/index.svelte';

export type Match = 'all' | 'any';

/** `label` is a message key, shown with `kindName`. */
export const KINDS: readonly { value: ItemKind; label: MessageKey | null; name?: string }[] = [
	{ value: 'epub', label: null, name: 'EPUB' },
	{ value: 'pdf', label: null, name: 'PDF' },
	{ value: 'audio', label: 'common.audiobook' },
	{ value: 'comic', label: 'common.comicOrManga' },
	{ value: 'mobi', label: null, name: 'MOBI / AZW3' },
	{ value: 'fb2', label: null, name: 'FB2' }
];

export type ReadStatusValue = 'unread' | 'want' | 'reading' | 'finished' | 'abandoned';
export const READ_STATUSES: readonly { value: ReadStatusValue; label: MessageKey }[] = [
	{ value: 'unread', label: 'common.unread' },
	{ value: 'want', label: 'common.wantToRead' },
	{ value: 'reading', label: 'common.reading' },
	{ value: 'finished', label: 'common.finished' },
	{ value: 'abandoned', label: 'common.abandoned' }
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
export const FIELDS: readonly { field: FieldName; label: MessageKey }[] = [
	{ field: 'text', label: 'web.filter.fieldText' },
	{ field: 'kind', label: 'common.format' },
	{ field: 'library_id', label: 'common.library' },
	{ field: 'author', label: 'common.author' },
	{ field: 'narrator', label: 'common.narrator' },
	{ field: 'series', label: 'web.filter.fieldSeries' },
	{ field: 'genre', label: 'web.filter.fieldGenre' },
	{ field: 'tag', label: 'web.filter.fieldTag' },
	{ field: 'language', label: 'common.language' },
	{ field: 'age_rating', label: 'web.filter.fieldAgeRating' },
	{ field: 'read_status', label: 'web.filter.fieldReadStatus' },
	{ field: 'rating', label: 'web.filter.fieldRating' },
	{ field: 'finished_on', label: 'web.filter.fieldFinishedOn' },
	{ field: 'added_at', label: 'web.filter.fieldAddedAt' },
	{ field: 'has_progress', label: 'web.filter.fieldHasProgress' },
	{ field: 'in_collection', label: 'web.filter.fieldInFolder' }
];

export function fieldLabel(field: FieldName): string {
	const found = FIELDS.find((f) => f.field === field);
	return found ? t(found.label) : field;
}

/** The name of a format in the current language. */
export function kindName(kind: string): string {
	const found = KINDS.find((k) => k.value === kind);
	if (!found) return kind;
	return found.label ? t(found.label) : (found.name ?? kind);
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
	if (!isRecord(raw)) return { c: null, reason: t('web.filter.conditionNotObject') };
	const keys = Object.keys(raw);
	if (keys.length !== 1) return { c: null, reason: t('web.filter.conditionManyFields') };
	const field = keys[0];
	const value = raw[field];
	const bad = (why: string): CondResult => ({ c: null, reason: `${field}: ${why}` });
	switch (field) {
		case 'kind': {
			const values = asList(value);
			if (!values.every((v) => typeof v === 'string' && KIND_VALUES.includes(v)))
				return bad(t('web.filter.unknownFormat'));
			return { c: { field, values: values as ItemKind[] }, reason: '' };
		}
		case 'library_id': {
			const values = asList(value);
			if (!values.every((v) => typeof v === 'number' && Number.isInteger(v)))
				return bad(t('web.filter.notLibraryId'));
			return { c: { field, values: values as number[] }, reason: '' };
		}
		case 'read_status': {
			const values = asList(value);
			if (!values.every((v) => typeof v === 'string' && STATUS_VALUES.includes(v)))
				return bad(t('web.filter.unknownStatus'));
			return { c: { field, values: values as ReadStatusValue[] }, reason: '' };
		}
		case 'author':
		case 'narrator':
		case 'series':
		case 'genre':
		case 'tag':
		case 'language':
		case 'text':
			if (typeof value !== 'string') return bad(t('web.filter.namesOnly'));
			return { c: { field, value }, reason: '' };
		case 'age_rating':
			if (value === 'unrated') return { c: { field, mode: 'unrated', value: '' }, reason: '' };
			if (typeof value === 'string') return { c: { field, mode: 'exact', value }, reason: '' };
			if (isRecord(value) && typeof value.max === 'string' && Object.keys(value).length === 1)
				return { c: { field, mode: 'max', value: value.max }, reason: '' };
			return bad(t('web.filter.notRating'));
		case 'rating': {
			if (value === 'none') return { c: { field, mode: 'none', min: null, max: null }, reason: '' };
			if (!isRecord(value)) return bad(t('web.filter.notRange'));
			const min = bound(value.min);
			const max = bound(value.max);
			if (min === undefined || max === undefined) return bad(t('web.filter.notNumber'));
			return { c: { field, mode: 'range', min, max }, reason: '' };
		}
		case 'finished_on':
		case 'added_at': {
			if (!isRecord(value)) return bad(t('web.filter.notDateRange'));
			const from = date(value.from);
			const to = date(value.to);
			if (from === undefined || to === undefined) return bad(t('web.filter.notDate'));
			return { c: { field, from, to }, reason: '' };
		}
		case 'has_progress':
			if (typeof value !== 'boolean') return bad(t('web.filter.notBoolean'));
			return { c: { field, value }, reason: '' };
		case 'in_collection':
			if (typeof value !== 'number' || !Number.isInteger(value))
				return bad(t('web.filter.notFolderId'));
			return { c: { field, id: value }, reason: '' };
		default:
			return { c: null, reason: t('web.filter.unknownField', { field }) };
	}
}

/**
 * A filter as the server stores it, back into rows. Filters the rows cannot show (groups inside
 * groups, ids instead of names) give `ok: false`: the builder then offers the JSON text.
 */
export function parseFilter(json: unknown): ParseResult {
	const no = (reason: string): ParseResult => ({ model: null, reason });
	if (!isRecord(json)) return no(t('web.filter.notObject'));
	const keys = Object.keys(json);
	if (keys.length !== 1) return no(t('web.filter.oneKey'));
	const key = keys[0];
	if (key !== 'all' && key !== 'any') {
		// A bare condition at the top: the same as an `all` of one.
		const single = parseCondition(json);
		return single.c
			? { model: { match: 'all', conditions: [single.c] }, reason: '' }
			: no(single.reason);
	}
	const list = json[key];
	if (!Array.isArray(list)) return no(t('web.filter.notList', { key }));
	const conditions: Condition[] = [];
	for (const raw of list) {
		if (isRecord(raw) && ('all' in raw || 'any' in raw)) return no(t('web.filter.nestedGroups'));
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
		return { model: null, reason: t('web.filter.invalidJson') };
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
			return c.values.length === 0 ? t('web.filter.pickFormat') : null;
		case 'library_id':
			return c.values.length === 0 ? t('web.filter.pickLibrary') : null;
		case 'read_status':
			return c.values.length === 0 ? t('web.filter.pickStatus') : null;
		case 'age_rating':
			return c.mode !== 'unrated' && c.value === '' ? t('web.filter.pickAgeRating') : null;
		case 'rating': {
			if (c.mode === 'none') return null;
			if (c.min === null && c.max === null) return t('web.filter.pickRating');
			for (const v of [c.min, c.max])
				if (v !== null && (!Number.isInteger(v) || v < 1 || v > 10))
					return t('web.filter.ratingRange');
			if (c.min !== null && c.max !== null && c.min > c.max) return t('web.filter.ratingOrder');
			return null;
		}
		case 'finished_on':
		case 'added_at': {
			if (c.from === '' && c.to === '') return t('web.filter.pickDate');
			if ((c.from !== '' && !validDate(c.from)) || (c.to !== '' && !validDate(c.to)))
				return t('web.filter.dateFormat');
			if (c.from !== '' && c.to !== '' && c.from > c.to) return t('web.filter.dateOrder');
			return null;
		}
		case 'has_progress':
			return null;
		case 'in_collection':
			return c.id === null ? t('web.filter.pickFolder') : null;
		default: {
			const text = c.value.trim();
			if (text === '') return t('web.filter.typeSomething');
			if ([...text].length > MAX_TEXT) return t('web.filter.maxCharacters', { max: MAX_TEXT });
			return null;
		}
	}
}

/** Mistakes the browser can see itself, one per condition. */
export function validateModel(model: FilterModel): Issue[] {
	const issues: Issue[] = [];
	if (model.conditions.length > MAX_CONDITIONS)
		issues.push({ index: null, message: t('web.filter.maxConditions', { max: MAX_CONDITIONS }) });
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
			return `${label}: ${list(c.values.map(kindName))}`;
		case 'library_id':
			return `${label}: ${list(c.values.map((id) => lookup.library?.(id) ?? `#${id}`))}`;
		case 'read_status':
			return `${label}: ${list(
				c.values.map((v) => {
					const status = READ_STATUSES.find((s) => s.value === v);
					return status ? t(status.label) : v;
				})
			)}`;
		case 'age_rating':
			if (c.mode === 'unrated') return t('web.filter.unratedValue', { label });
			return c.mode === 'max'
				? t('web.filter.upTo', { label, value: c.value })
				: `${label}: ${c.value}`;
		case 'rating':
			if (c.mode === 'none') return t('web.filter.ratingNone', { label });
			if (c.min !== null && c.max !== null)
				return t('web.filter.starsBetween', { label, min: stars(c.min), max: stars(c.max) });
			return c.min !== null
				? t('web.filter.starsOrMore', { label, value: stars(c.min) })
				: t('web.filter.starsOrLess', { label, value: stars(c.max) });
		case 'finished_on':
		case 'added_at':
			if (c.from && c.to) return t('web.filter.range', { label, from: c.from, to: c.to });
			return c.from
				? t('web.filter.from', { label, from: c.from })
				: t('web.filter.until', { label, to: c.to });
		case 'has_progress':
			return c.value ? label : t('web.filter.valueNo', { label });
		case 'in_collection':
			return `${label}: ${c.id === null ? '?' : (lookup.folder?.(c.id) ?? `#${c.id}`)}`;
		default:
			return `${label}: ${c.value}`;
	}
}
