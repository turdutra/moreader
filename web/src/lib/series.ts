// Series, volumes and chapters (ADR 0012): the labels and the choices the pages make. Pure.
import { t } from './i18n/index.svelte';
import type { SeriesWork } from './api/comics';

/** `2` -> "2", `2.5` -> "2.5", `10.0` -> "10". */
export function formatNumber(n: number): string {
	return Number.isInteger(n) ? String(n) : String(Math.round(n * 1000) / 1000);
}

interface Numbered {
	volume_number?: number | null;
	chapter_number?: number | null;
	volume_end?: number | null;
	chapter_end?: number | null;
}

function isNumber(n: number | null | undefined): n is number {
	return typeof n === 'number' && Number.isFinite(n);
}

/** "2", or "1–3" for a file that holds a range. */
export function formatRange(first: number, end: number | null | undefined): string {
	return isNumber(end) ? `${formatNumber(first)}–${formatNumber(end)}` : formatNumber(first);
}

/** "Vol. 2 Ch. 10", "Vol. 2", "Ch. 10", or null when the work has neither. */
export function volumeLabel(work: Numbered): string | null {
	const parts: string[] = [];
	if (isNumber(work.volume_number))
		parts.push(t('common.volume', { number: formatRange(work.volume_number, work.volume_end) }));
	if (isNumber(work.chapter_number))
		parts.push(t('common.chapter', { number: formatRange(work.chapter_number, work.chapter_end) }));
	return parts.length > 0 ? parts.join(' ') : null;
}

/**
 * The line on a library card for a work in a series: its volume and chapter, else its position
 * in the series (`#2`), else null.
 */
export function workNumberLabel(
	work: Numbered & { series?: { index?: number | null } | null }
): string | null {
	const label = volumeLabel(work);
	if (label) return label;
	const index = work.series?.index;
	return isNumber(index) ? `#${formatNumber(index)}` : null;
}

/**
 * The series line of a library card: "Berserk · Vol. 2 Ch. 10", "Dune #2" (a series position
 * from before ADR 0012), the series name alone, or just the volume. Null for a loose book.
 */
export function seriesCardLabel(
	work: Numbered & { series?: { name: string; index?: number | null } | null }
): string | null {
	const numbers = volumeLabel(work);
	const series = work.series;
	if (!series) return numbers;
	if (numbers) return `${series.name} · ${numbers}`;
	return isNumber(series.index) ? `${series.name} #${formatNumber(series.index)}` : series.name;
}

/** A work with neither a volume nor a chapter is a special (one-shot, extra, omake). */
export function isSpecial(work: Numbered): boolean {
	return !isNumber(work.volume_number) && !isNumber(work.chapter_number);
}

/** The text of an entry on the series page: its numbers, or "Special". */
export function entryLabel(work: SeriesWork): string {
	return volumeLabel(work) ?? (isSpecial(work) ? t('web.series.special') : '');
}

export type SeriesGroupKey = 'volumes' | 'chapters' | 'specials';

export interface SeriesGroup {
	key: SeriesGroupKey;
	title: string;
	works: SeriesWork[];
}

const GROUP_TITLES = {
	volumes: 'web.series.volumes',
	chapters: 'web.series.chapters',
	specials: 'web.series.specials'
} as const;

/**
 * Split a series into volumes (has a volume number), chapters (a chapter number only) and
 * specials (neither). The order inside each group is the order the server gave; empty groups are
 * left out and the groups come in that fixed order.
 */
export function groupSeriesWorks(works: SeriesWork[]): SeriesGroup[] {
	const buckets: Record<SeriesGroupKey, SeriesWork[]> = { volumes: [], chapters: [], specials: [] };
	for (const work of works) {
		if (isNumber(work.volume_number)) buckets.volumes.push(work);
		else if (isNumber(work.chapter_number)) buckets.chapters.push(work);
		else buckets.specials.push(work);
	}
	return (['volumes', 'chapters', 'specials'] as const)
		.filter((key) => buckets[key].length > 0)
		.map((key) => ({ key, title: t(GROUP_TITLES[key]), works: buckets[key] }));
}

/** Same threshold as the server's Continue row (db::progress::FINISHED_PERCENT). */
export const FINISHED_PERCENT = 99;

export function workPercent(work: SeriesWork): number {
	const p = work.progress_percent;
	return typeof p === 'number' && Number.isFinite(p) ? Math.min(100, Math.max(0, p)) : 0;
}

export function isFinishedWork(work: SeriesWork): boolean {
	return work.my_read_status === 'finished' || workPercent(work) >= FINISHED_PERCENT;
}

/** Can the work be opened in the reader now? */
export function isReadable(work: SeriesWork): boolean {
	return !work.missing && typeof work.item_id === 'number';
}

/** The first work I have not finished, in the order of the list; null when all are done. */
export function firstUnfinished(works: SeriesWork[]): SeriesWork | null {
	return works.find((w) => isReadable(w) && !isFinishedWork(w)) ?? null;
}

/** How many works of the series I finished. */
export function finishedCount(works: SeriesWork[]): number {
	return works.filter(isFinishedWork).length;
}

/** The readable work after `workId` in the list (what "next volume" opens), or null. */
export function nextWork(works: SeriesWork[], workId: number): SeriesWork | null {
	const at = works.findIndex((w) => w.id === workId);
	if (at < 0) return null;
	return works.slice(at + 1).find(isReadable) ?? null;
}

/** The label of the main button of the series page. */
export function continueLabel(works: SeriesWork[]): string {
	const target = firstUnfinished(works);
	if (!target) return t('web.series.readAgain');
	const name = entryLabel(target) || target.title;
	const percent = workPercent(target);
	if (percent > 0) return t('web.series.continuePercent', { name, percent: Math.round(percent) });
	return finishedCount(works) > 0
		? t('web.series.continueWith', { name })
		: t('web.series.start', { name });
}

/** "Left to right", "Right to left (manga)" or "Webtoon (vertical scroll)". */
export function readingDirectionLabel(direction: string): string {
	switch (direction) {
		case 'rtl':
			return t('common.rightToLeftManga');
		case 'webtoon':
			return t('common.webtoonVertical');
		default:
			return t('common.leftToRight');
	}
}

/**
 * Too long for three lines, so it is folded and gets a button. Shorter ones are shown whole, so
 * that nothing is ever hidden without a way to see it.
 */
export function isLongDescription(text: string): boolean {
	return text.length > 200 || text.split('\n').length > 3;
}

/** The volume through which a comic series is identified (ADR 0029): its first comic, or null. */
export function identifyTarget(works: SeriesWork[]): SeriesWork | null {
	const comics = works.filter((w) => w.kinds.includes('comic'));
	return comics.find((w) => !w.missing) ?? comics[0] ?? null;
}
