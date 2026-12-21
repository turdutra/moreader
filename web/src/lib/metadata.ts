// Pure helpers for metadata matching and the work editor: no network, no DOM.
import type { WorkEdit } from './api/metadata';
import type { WorkDetail } from './api/works';
import { groupCredits } from './format';

/** `0.934` -> `93%`. */
export function scorePercent(score: number): string {
	if (!Number.isFinite(score)) return '';
	return `${Math.round(Math.min(1, Math.max(0, score)) * 100)}%`;
}

export type ScoreLevel = 'high' | 'medium' | 'low';

/** How much to trust a score: high is what would be applied automatically. */
export function scoreLevel(score: number): ScoreLevel {
	if (score >= 0.85) return 'high';
	if (score >= 0.6) return 'medium';
	return 'low';
}

const PROVIDER_LABELS: Record<string, string> = {
	openlibrary: 'Open Library',
	googlebooks: 'Google Books',
	hardcover: 'Hardcover',
	audnexus: 'Audnexus'
};

export function providerLabel(provider: string): string {
	return PROVIDER_LABELS[provider] ?? provider;
}

/** Names from a text box: one per line, or separated by `;` (a comma is part of a name). */
export function splitNames(text: string): string[] {
	return text
		.split(/[\n;]/)
		.map((name) => name.trim())
		.filter((name) => name !== '');
}

/** Names as the text box shows them. */
export function namesText(names: string[]): string {
	return names.join('\n');
}

/** The fields of the edit form, all as text. */
export interface EditForm {
	title: string;
	subtitle: string;
	description: string;
	seriesName: string;
	seriesIndex: string;
	language: string;
	isbn: string;
	asin: string;
	publishedYear: string;
	authors: string;
	narrators: string;
}

/** The form filled with what the work has now. */
export function formFromWork(work: WorkDetail): EditForm {
	const groups = groupCredits(work.authors);
	return {
		title: work.title,
		subtitle: work.subtitle ?? '',
		description: work.description ?? '',
		seriesName: work.series?.name ?? '',
		seriesIndex:
			work.series?.index === null || work.series?.index === undefined
				? ''
				: String(work.series.index),
		language: work.language ?? '',
		isbn: work.isbn ?? '',
		asin: work.asin ?? '',
		publishedYear:
			work.published_year === null || work.published_year === undefined
				? ''
				: String(work.published_year),
		authors: namesText(groups.authors.map((c) => c.name)),
		narrators: namesText(groups.narrators.map((c) => c.name))
	};
}

export interface BuiltEdit {
	/** Only the fields that differ from the work. Empty when nothing changed. */
	edit: WorkEdit;
	errors: string[];
}

function sameNames(a: string[], b: string[]): boolean {
	return a.length === b.length && a.every((name, i) => name === b[i]);
}

/**
 * The request body for the changes in `form`: only fields that differ from `work`, blank
 * optional fields as `null` (clear), and `unlock` for the fields to hand back to matching.
 * Mistakes are listed in `errors` (the server checks again).
 */
export function buildEdit(work: WorkDetail, form: EditForm, unlock: string[] = []): BuiltEdit {
	const before = formFromWork(work);
	const edit: WorkEdit = {};
	const errors: string[] = [];
	const changed = (field: keyof EditForm) => form[field].trim() !== before[field].trim();
	const orNull = (text: string) => (text.trim() === '' ? null : text.trim());

	if (changed('title')) {
		if (form.title.trim() === '') errors.push('The title cannot be empty.');
		else edit.title = form.title.trim();
	}
	if (changed('subtitle')) edit.subtitle = orNull(form.subtitle);
	if (changed('description')) edit.description = orNull(form.description);
	if (changed('language')) edit.language = orNull(form.language)?.toLowerCase() ?? null;
	if (changed('isbn')) edit.isbn = orNull(form.isbn);
	if (changed('asin')) edit.asin = orNull(form.asin)?.toUpperCase() ?? null;

	if (changed('publishedYear')) {
		const text = form.publishedYear.trim();
		if (text === '') edit.published_year = null;
		else if (!/^\d{1,4}$/.test(text) || Number(text) < 1) {
			errors.push('The year is a number such as 1965.');
		} else edit.published_year = Number(text);
	}

	if (changed('seriesName') || changed('seriesIndex')) {
		const name = form.seriesName.trim();
		const indexText = form.seriesIndex.trim();
		if (name === '') {
			if (indexText !== '') errors.push('Give the series a name, or clear its position.');
			else edit.series = null;
		} else if (indexText !== '' && !Number.isFinite(Number(indexText))) {
			errors.push('The position in the series is a number such as 2 or 2.5.');
		} else {
			edit.series = { name, index: indexText === '' ? null : Number(indexText) };
		}
	}

	const authors = splitNames(form.authors);
	if (!sameNames(authors, splitNames(before.authors))) edit.authors = authors;
	const narrators = splitNames(form.narrators);
	if (!sameNames(narrators, splitNames(before.narrators))) edit.narrators = narrators;

	if (unlock.length > 0) edit.unlock = unlock;
	return { edit, errors };
}

/** True if `edit` changes anything (an `unlock` alone counts). */
export function hasChanges(edit: WorkEdit): boolean {
	return Object.keys(edit).length > 0;
}

/** Is a field locked (set by hand, so matching leaves it alone)? */
export function isLocked(work: Pick<WorkDetail, 'locked_fields'>, field: string): boolean {
	return work.locked_fields.includes(field);
}

/** Lock state of the form fields that map to lockable names. */
export const FIELD_LOCKS: Record<keyof EditForm, string> = {
	title: 'title',
	subtitle: 'subtitle',
	description: 'description',
	seriesName: 'series',
	seriesIndex: 'series',
	language: 'language',
	isbn: 'isbn',
	asin: 'asin',
	publishedYear: 'published_year',
	authors: 'authors',
	narrators: 'narrators'
};

/** `1965 · Hardcover · en`: the small print under a candidate. */
export function candidateDetails(c: {
	provider: string;
	published_year?: number | null;
	language?: string | null;
}): string {
	return [
		c.published_year ? String(c.published_year) : '',
		providerLabel(c.provider),
		c.language ?? ''
	]
		.filter((part) => part !== '')
		.join(' · ');
}

/** Text for the result of "re-match". */
export function matchResultText(result: string, message?: string | null): string {
	switch (result) {
		case 'applied':
			return `Matched${message ? `: ${message}` : ''}.`;
		case 'needs_review':
			return 'No clear match: it needs review. See Identify for the best candidates.';
		case 'no_providers':
			return 'No metadata provider is enabled on this server.';
		default:
			return `Could not reach the providers${message ? `: ${message}` : ''}. Try again later.`;
	}
}

export const MATCH_STATE_LABELS: Record<string, string> = {
	unmatched: 'Not matched yet',
	auto_matched: 'Matched automatically',
	needs_review: 'Needs review',
	confirmed: 'Matched by you',
	no_match: 'Marked as having no match'
};
