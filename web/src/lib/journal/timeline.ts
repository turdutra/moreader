// The timeline of the Journal: grouping by month, the dates of an entry, and which entry a deep
// link means. Pure.
import type { JournalEntry, UnreadReview } from '../api/journal';
import type { ReadInfo, ReviewInfo } from '../api/reviews';
import { describeDates, isValidDate, monthName } from '../dates';

export interface MonthGroup {
	/** `YYYY-MM`, or `earlier` for reads of unknown date. */
	key: string;
	year: number | null;
	month: number | null;
	entries: JournalEntry[];
}

export const EARLIER = 'earlier';

/** Group entries (already newest first, unknown dates last) by month. */
export function groupByMonth(entries: readonly JournalEntry[]): MonthGroup[] {
	const groups: MonthGroup[] = [];
	for (const entry of entries) {
		const date = entry.date && isValidDate(entry.date) ? entry.date : null;
		const key = date ? date.slice(0, 7) : EARLIER;
		const last = groups.at(-1);
		if (last && last.key === key) last.entries.push(entry);
		else
			groups.push({
				key,
				year: date ? Number(date.slice(0, 4)) : null,
				month: date ? Number(date.slice(5, 7)) : null,
				entries: [entry]
			});
	}
	return groups;
}

/** "March 2024" (`março de 2024`); `''` for the unknown-date group. */
export function monthTitle(group: Pick<MonthGroup, 'year' | 'month'>): string {
	if (group.year === null || group.month === null) return '';
	const name = monthName(group.month);
	return `${name.charAt(0).toUpperCase()}${name.slice(1)} ${group.year}`;
}

/** The dates of a read: with month precision only the month, with unknown dates nothing. */
export function readDates(read: ReadInfo): string {
	if (read.date_precision === 'unknown') return '';
	if (read.date_precision === 'month' && read.finished_on && isValidDate(read.finished_on)) {
		return monthTitle({
			year: Number(read.finished_on.slice(0, 4)),
			month: Number(read.finished_on.slice(5, 7))
		});
	}
	return describeDates(read.started_on, read.finished_on);
}

/** Has the review words (not only stars)? */
export function hasText(review: ReviewInfo | null | undefined): boolean {
	return (review?.body ?? '').trim() !== '';
}

/**
 * The read a book's "Write a review" opens: the newest finished or abandoned one (it carries the
 * review), else the one being read. `reads` are newest first, as the server lists them. `null`:
 * the book has no read, the Journal asks when it was read.
 */
export function reviewReadId(reads: readonly ReadInfo[]): number | null {
	const closed = reads.filter((r) => r.status === 'finished' || r.status === 'abandoned');
	const date = (r: ReadInfo) => r.finished_on ?? r.started_on ?? '';
	const newest = [...closed].sort((a, b) => date(b).localeCompare(date(a)) || b.id - a.id)[0];
	return newest?.id ?? reads.find((r) => r.status === 'reading')?.id ?? null;
}

/** The same book in every list after its review changed (every read of it says `has_review`). */
export function withReview<T extends JournalEntry>(
	entries: readonly T[],
	workId: number,
	carrierRead: number,
	review: ReviewInfo | null
): T[] {
	return entries.map((e) =>
		e.work.id !== workId
			? e
			: { ...e, has_review: review !== null, review: e.read.id === carrierRead ? review : null }
	);
}

export function withUnreadReview(
	unread: readonly UnreadReview[],
	workId: number,
	review: ReviewInfo | null
): UnreadReview[] {
	return unread.flatMap((u) => {
		if (u.work.id !== workId) return [u];
		return review ? [{ ...u, review }] : [];
	});
}

/** The last twelve months and the years before them, for "When did you read it?". */
export function yearsBack(now: Date = new Date(), count = 80): number[] {
	return Array.from({ length: count }, (_, i) => now.getFullYear() - i);
}

/** The months of `year` that have begun (the server refuses a month in the future). */
export function monthsOf(year: number, now: Date = new Date()): number[] {
	const last = year >= now.getFullYear() ? now.getMonth() + 1 : 12;
	return Array.from({ length: last }, (_, i) => i + 1);
}
