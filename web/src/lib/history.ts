// Pure helpers for the reading history page.
import type { components } from './api/schema';
import { dateOfTimestamp, yearOf } from './dates';

type ReadEntry = components['schemas']['ReadEntry'];

/** The day a read is filed under: the day it ended, else started, else was added. */
export function entryDate(entry: ReadEntry): string {
	return entry.read.finished_on ?? entry.read.started_on ?? dateOfTimestamp(entry.read.created_at);
}

export interface YearGroup {
	year: number;
	entries: ReadEntry[];
}

/** Group entries (already newest first) by the year of [`entryDate`], newest year first. */
export function groupByYear(entries: ReadEntry[]): YearGroup[] {
	const groups: YearGroup[] = [];
	for (const entry of entries) {
		const year = yearOf(entryDate(entry)) ?? 0;
		const last = groups.at(-1);
		if (last && last.year === year) last.entries.push(entry);
		else groups.push({ year, entries: [entry] });
	}
	return groups;
}

/** The message of each reading status: show it with `t()`. */
export const STATUS_LABELS = {
	want: 'common.wantToRead',
	reading: 'common.reading',
	finished: 'common.finished',
	abandoned: 'common.abandoned'
} as const;

/** The years to offer in a filter: the ones with data, plus `current`, newest first. */
export function yearChoices(available: number[], current: number): number[] {
	return [...new Set([...available, current])].sort((a, b) => b - a);
}
