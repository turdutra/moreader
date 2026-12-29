// The cards of the Library's one list (ADR 0034): a book or a series. Pure and tested.
import type { SeriesSummary } from '../api/comics';
import type { LibraryEntry } from '../api/library';
import type { OrganisedWork } from '../api/organise';
import { t } from '../i18n/index.svelte';
import { filterCount, isEmpty, type LibraryFilters } from './filters';

export function entryKey(entry: LibraryEntry): string {
	return entry.series ? `s${entry.series.id}` : `w${entry.work!.id}`;
}

/** The books that are cards of their own. */
export function entryWorks(entries: readonly LibraryEntry[]): OrganisedWork[] {
	return entries.flatMap((e) => (e.work ? [e.work] : []));
}

/** The next page after the loaded ones; a card that moved between the two is not shown twice. */
export function appendEntries(
	loaded: readonly LibraryEntry[],
	next: readonly LibraryEntry[]
): LibraryEntry[] {
	const seen = new Set(loaded.map(entryKey));
	return [...loaded, ...next.filter((e) => !seen.has(entryKey(e)))];
}

/** The list after the book cards changed (hidden ones leave or are marked). */
export function withWorks(
	entries: readonly LibraryEntry[],
	works: readonly OrganisedWork[]
): LibraryEntry[] {
	const now = new Map(works.map((w) => [w.id, w]));
	return entries.flatMap((e) => {
		if (!e.work) return [e];
		const work = now.get(e.work.id);
		return work ? [{ work }] : [];
	});
}

/**
 * Which books each series card stands for, read off the ids of everything that matches: they come
 * in the order of the cards, the books of a series together. Stops where the two no longer agree,
 * or where the ids were cut off.
 */
export function booksBySeries(
	entries: readonly LibraryEntry[],
	ids: readonly number[]
): Map<number, number[]> {
	const found = new Map<number, number[]>();
	let at = 0;
	for (const entry of entries) {
		if (entry.series) {
			const end = at + entry.series.matching_count;
			if (end > ids.length) break;
			found.set(entry.series.id, ids.slice(at, end));
			at = end;
		} else if (ids[at] === entry.work?.id) {
			at += 1;
		} else {
			break;
		}
	}
	return found;
}

/**
 * The line under a series: "12 books · 3 read", or how many of them match when the filter or the
 * search is on.
 */
export function seriesCountText(
	series: SeriesSummary,
	filters: LibraryFilters,
	searching: boolean
): string {
	const args = { count: series.matching_count, total: series.work_count };
	if (!isEmpty(filters)) {
		// Words for one format filter alone.
		const formats = filterCount(filters) === filters.formats.length ? filters.formats : [];
		if (formats.length > 0) {
			if (formats.every((f) => f === 'audio')) return t('web.library.seriesAudio', args);
			if (formats.every((f) => f === 'comic')) return t('web.library.seriesComic', args);
			if (formats.every((f) => f !== 'audio' && f !== 'comic'))
				return t('web.library.seriesEbook', args);
		}
		return t('web.library.seriesMatch', args);
	}
	if (searching && series.matching_count < series.work_count)
		return t('web.library.seriesMatch', args);
	const base = t('common.books', { count: series.work_count });
	return series.finished_count > 0
		? `${base} · ${t('web.series.readCount', { count: series.finished_count })}`
		: base;
}
