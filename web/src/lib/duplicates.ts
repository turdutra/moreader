// What the "Find duplicates" page shows of a group (ADR 0039, 12): the facts of each copy, and
// which of them differ between the copies.
import type { DuplicateGroup, DuplicateItem, DuplicateWork } from './api/duplicates';
import { formatBytes, formatDuration } from './format';
import { intlLocale, t, type MessageKey } from './i18n/index.svelte';
import { kindLabel } from './reader/route';

export interface Fact {
	label: MessageKey;
	value: string;
	/** Another copy of the group says something else. */
	differs: boolean;
}

type Row = [MessageKey, string];

/** `pt-BR` as "Brazilian Portuguese"; a code the browser does not know stays as it is. */
function language(code: string | null | undefined): string {
	if (!code) return '';
	try {
		return new Intl.DisplayNames([intlLocale()], { type: 'language' }).of(code) ?? code;
	} catch {
		return code;
	}
}

function series(work: DuplicateWork): string {
	const number = work.series?.index ?? work.volume_number ?? work.chapter_number;
	const end = work.volume_end ?? work.chapter_end;
	const range = end === null || end === undefined ? `${number}` : `${number}–${end}`;
	return [work.series?.name, number === null || number === undefined ? '' : `#${range}`]
		.filter(Boolean)
		.join(' ');
}

function workRows(work: DuplicateWork): Row[] {
	return [
		['common.title', work.title],
		['common.subtitle', work.subtitle ?? ''],
		['common.authors', work.authors.join(', ')],
		['common.series', series(work)],
		['common.year', work.published_year?.toString() ?? ''],
		['common.language', language(work.language)],
		['web.duplicates.isbn', work.isbn ?? ''],
		['web.duplicates.asin', work.asin ?? '']
	];
}

function itemRows(item: DuplicateItem): Row[] {
	return [
		['common.format', kindLabel(item.kind)],
		['web.duplicates.size', formatBytes(item.size)],
		['web.duplicates.length', formatDuration(item.duration_s)],
		['web.duplicates.pages', item.pages?.toString() ?? ''],
		['common.library', item.library],
		['web.duplicates.path', item.path]
	];
}

/** The rows that any of the lists has something for, marked where the lists disagree. */
function compare(lists: Row[][]): Fact[][] {
	const columns = lists[0]?.length ?? 0;
	const values = Array.from({ length: columns }, (_, i) => new Set(lists.map((l) => l[i][1])));
	return lists.map((rows) =>
		rows
			.map(([label, value], i) => ({ label, value: value || '–', differs: values[i].size > 1 }))
			.filter((_, i) => [...values[i]].some((v) => v !== ''))
	);
}

export interface Column {
	work: DuplicateWork;
	facts: Fact[];
	items: { item: DuplicateItem; facts: Fact[] }[];
}

/** One column per work; its items are compared with all items of the group. */
export function columns(group: DuplicateGroup): Column[] {
	const works = compare(group.works.map(workRows));
	const items = group.works.flatMap((w) => w.items);
	const facts = compare(items.map(itemRows));
	return group.works.map((work, i) => ({
		work,
		facts: works[i],
		items: work.items.map((item) => ({ item, facts: facts[items.indexOf(item)] }))
	}));
}

export const reasonText = (group: DuplicateGroup): string =>
	t(
		{
			same_file: 'web.duplicates.sameFile',
			same_id: 'web.duplicates.sameId',
			similar: 'web.duplicates.similar'
		}[group.reason] as 'web.duplicates.similar'
	);

/** The items that "These are different" names for a work that has the same file twice. */
export const twins = (work: DuplicateWork): number[] =>
	work.items.filter((i) => i.same_file !== null && i.same_file !== undefined).map((i) => i.id);
