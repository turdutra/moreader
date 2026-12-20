// Pure helpers for calendar dates written `YYYY-MM-DD` (what the API uses for reads). They have
// no time zone: a date is the reader's own day.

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

const MONTHS = [
	'January',
	'February',
	'March',
	'April',
	'May',
	'June',
	'July',
	'August',
	'September',
	'October',
	'November',
	'December'
];

/** `3` -> `March`; `''` outside 1 to 12. */
export function monthName(month: number): string {
	return MONTHS[month - 1] ?? '';
}

/** `3` -> `Mar`. */
export function monthShort(month: number): string {
	return monthName(month).slice(0, 3);
}

/** `2024-03-09` -> `9 Mar 2024` (English, whatever the browser language, so tests are stable). */
export function formatDate(date: string | null | undefined): string {
	if (!date || !isValidDate(date)) return '';
	return `${Number(date.slice(8, 10))} ${monthShort(Number(date.slice(5, 7)))} ${date.slice(0, 4)}`;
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
	if (started) return `since ${formatDate(started)}`;
	return '';
}

/** A unix-seconds timestamp as the local `YYYY-MM-DD` of that moment. */
export function dateOfTimestamp(seconds: number): string {
	return todayLocal(new Date(seconds * 1000));
}
