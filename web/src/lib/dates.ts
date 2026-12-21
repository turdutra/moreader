// Pure helpers for calendar dates written `YYYY-MM-DD` (what the API uses for reads). They have
// no time zone: a date is the reader's own day.

import { locale, t } from './i18n/index.svelte';

const DATE = /^(\d{4})-(\d{2})-(\d{2})$/;

function daysInMonth(year: number, month: number): number {
	return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

/** Is it a real day written `YYYY-MM-DD` (year 1000 to 9999)? */
export function isValidDate(text: string): boolean {
	const m = DATE.exec(text);
	if (!m) return false;
	const year = Number(m[1]);
	const month = Number(m[2]);
	const day = Number(m[3]);
	return year >= 1000 && month >= 1 && month <= 12 && day >= 1 && day <= daysInMonth(year, month);
}

/** Today's date on this device (local time), as `YYYY-MM-DD`. */
export function todayLocal(now: Date = new Date()): string {
	const y = String(now.getFullYear()).padStart(4, '0');
	const m = String(now.getMonth() + 1).padStart(2, '0');
	const d = String(now.getDate()).padStart(2, '0');
	return `${y}-${m}-${d}`;
}

/**
 * This device's time zone at `at`, in minutes east of UTC (UTC+2 gives 120, UTC-3 gives -180):
 * what the API takes as `tz_offset_minutes`. Always inside the API's -840..840 range.
 */
export function tzOffsetMinutes(at: Pick<Date, 'getTimezoneOffset'> = new Date()): number {
	// getTimezoneOffset() is minutes *behind* UTC and is -0 (not 0) in UTC.
	const minutes = -at.getTimezoneOffset();
	if (!Number.isFinite(minutes)) return 0;
	return Math.min(840, Math.max(-840, Math.round(minutes))) || 0;
}

/** The year of a `YYYY-MM-DD` date, or `null` if it is not one. */
export function yearOf(date: string | null | undefined): number | null {
	return date && isValidDate(date) ? Number(date.slice(0, 4)) : null;
}

/** The name of a month in the language in use; `''` outside 1 to 12. */
function month(number: number, width: 'long' | 'short'): string {
	if (!Number.isInteger(number) || number < 1 || number > 12) return '';
	const tag = locale() === 'en' ? 'en-US' : locale();
	return new Intl.DateTimeFormat(tag, { month: width, timeZone: 'UTC' }).format(
		Date.UTC(2000, number - 1, 1)
	);
}

/** `3` -> `March` (`março`); `''` outside 1 to 12. */
export function monthName(number: number): string {
	return month(number, 'long');
}

/** `3` -> `Mar` (`mar`). */
export function monthShort(number: number): string {
	return month(number, 'short').replace(/\.$/, '');
}

/** `2024-03-09` -> `9 Mar 2024` in English (whatever the browser, so tests are stable), `9 de
 * mar. de 2024` in Portuguese. */
export function formatDate(date: string | null | undefined): string {
	if (!date || !isValidDate(date)) return '';
	const [year, monthNumber, day] = date.split('-').map(Number);
	if (locale() === 'en') return `${day} ${monthShort(monthNumber)} ${date.slice(0, 4)}`;
	return new Intl.DateTimeFormat(locale(), { dateStyle: 'medium', timeZone: 'UTC' }).format(
		Date.UTC(year, monthNumber - 1, day)
	);
}

/** `Started 1 Mar 2024 · finished 20 Mar 2024`-style text for the dates of a read. */
export function describeDates(
	started: string | null | undefined,
	finished: string | null | undefined
): string {
	if (started && finished) {
		return started === finished
			? formatDate(started)
			: `${formatDate(started)} → ${formatDate(finished)}`;
	}
	if (finished) return formatDate(finished);
	if (started) return t('web.dates.since', { date: formatDate(started) });
	return '';
}

/** A unix-seconds timestamp as the local `YYYY-MM-DD` of that moment. */
export function dateOfTimestamp(seconds: number): string {
	return todayLocal(new Date(seconds * 1000));
}
