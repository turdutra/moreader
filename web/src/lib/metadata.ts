// Pure helpers for metadata matching and the work editor: no network, no DOM.
import { t, type MessageKey } from './i18n/index.svelte';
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
	audnexus: 'Audnexus',
	anilist: 'AniList'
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
	/** Slugs, one per line. */
	genres: string;
	/** One per line. */
	tags: string;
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
		narrators: namesText(groups.narrators.map((c) => c.name)),
		genres: namesText(work.genres ?? []),
		tags: namesText(work.tags ?? [])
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
		if (form.title.trim() === '') errors.push(t('web.metadata.titleEmpty'));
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
			errors.push(t('web.metadata.yearNumber'));
		} else edit.published_year = Number(text);
	}

	if (changed('seriesName') || changed('seriesIndex')) {
		const name = form.seriesName.trim();
		const indexText = form.seriesIndex.trim();
		if (name === '') {
			if (indexText !== '') errors.push(t('web.metadata.seriesName'));
			else edit.series = null;
		} else if (indexText !== '' && !Number.isFinite(Number(indexText))) {
			errors.push(t('web.metadata.seriesIndex'));
		} else {
			edit.series = { name, index: indexText === '' ? null : Number(indexText) };
		}
	}

	const authors = splitNames(form.authors);
	if (!sameNames(authors, splitNames(before.authors))) edit.authors = authors;
	const narrators = splitNames(form.narrators);
	if (!sameNames(narrators, splitNames(before.narrators))) edit.narrators = narrators;

	const genres = splitNames(form.genres);
	if (!sameNames(genres, splitNames(before.genres))) edit.genres = genres;
	// A tag may hold a `;`: only lines split them.
	const lines = (text: string) =>
		text
			.split('\n')
			.map((line) => line.trim())
			.filter((line) => line !== '');
	const tags = lines(form.tags);
	if (!sameNames(tags, lines(before.tags))) edit.tags = tags;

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
	narrators: 'narrators',
	genres: 'genres',
	tags: 'tags'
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
			return message ? t('web.metadata.matchedWith', { message }) : t('web.metadata.matched');
		case 'needs_review':
			return t('web.metadata.needsReview');
		case 'no_providers':
			return t('web.metadata.noProviders');
		default:
			return message
				? t('web.metadata.unreachableWith', { message })
				: t('web.metadata.unreachable');
	}
}

/** The message of each match state: show it with `t()`. */
export const MATCH_STATE_LABELS: Record<string, MessageKey> = {
	unmatched: 'web.metadata.unmatched',
	auto_matched: 'web.metadata.autoMatched',
	needs_review: 'common.needsReview',
	confirmed: 'common.matchedByUser',
	no_match: 'web.metadata.noMatch'
};
