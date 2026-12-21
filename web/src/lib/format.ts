// Pure helpers for showing values.
import { ApiError } from './api/client';
import type { ContributorInfo, FileInfo } from './api/works';

/** Seconds as `h:mm` (rounded to the minute): 3725 -> `1:02`. */
export function formatDuration(seconds: number | null | undefined): string {
	if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
		return '';
	}
	const minutes = Math.round(seconds / 60);
	const h = Math.floor(minutes / 60);
	const m = minutes % 60;
	return `${h}:${String(m).padStart(2, '0')}`;
}

/** Seconds as `m:ss`, or `h:mm:ss` from one hour (track lengths). */
export function formatClock(seconds: number | null | undefined): string {
	if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
		return '';
	}
	const total = Math.floor(seconds);
	const h = Math.floor(total / 3600);
	const m = Math.floor((total % 3600) / 60);
	const s = total % 60;
	const ss = String(s).padStart(2, '0');
	return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** Bytes as `12.3 MB` (powers of 1024). */
export function formatBytes(bytes: number): string {
	if (!Number.isFinite(bytes) || bytes < 0) return '';
	const units = ['B', 'KB', 'MB', 'GB', 'TB'];
	let value = bytes;
	let unit = 0;
	while (value >= 1024 && unit < units.length - 1) {
		value /= 1024;
		unit += 1;
	}
	return unit === 0 ? `${value} B` : `${value.toFixed(value >= 100 ? 0 : 1)} ${units[unit]}`;
}

/** A Unix-seconds or ISO timestamp as a local date and time; `fallback` when unknown. */
/** The admin's line about the last identification of a book (ADR 0022). */
export function identifiedText(by: string | null | undefined, at: number): string {
	const date = new Date(at * 1000).toLocaleDateString(undefined, { dateStyle: 'medium' });
	return `Identified by ${by ?? 'a deleted user'} · ${date}`;
}

export function formatTimestamp(
	value: number | string | null | undefined,
	fallback = 'never'
): string {
	if (value === null || value === undefined || value === '') return fallback;
	const date = typeof value === 'number' ? new Date(value * 1000) : new Date(value);
	if (Number.isNaN(date.getTime())) return fallback;
	return date.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

/** The last part of a relative path: `Dune/01.mp3` -> `01.mp3`. */
export function basename(path: string): string {
	const parts = path.split('/');
	return parts[parts.length - 1] || path;
}

/** Audio tracks in play order: by track number (unnumbered last), then by path. */
export function sortTracks<T extends Pick<FileInfo, 'track_no' | 'path'>>(files: T[]): T[] {
	return [...files].sort((a, b) => {
		const an = a.track_no ?? Number.POSITIVE_INFINITY;
		const bn = b.track_no ?? Number.POSITIVE_INFINITY;
		if (an !== bn) return an < bn ? -1 : 1;
		return a.path.localeCompare(b.path, undefined, { numeric: true });
	});
}

export interface CreditGroups {
	authors: ContributorInfo[];
	narrators: ContributorInfo[];
	translators: ContributorInfo[];
}

/** Split credits by role, keeping the credit order. */
export function groupCredits(credits: ContributorInfo[]): CreditGroups {
	return {
		authors: credits.filter((c) => c.role === 'author'),
		narrators: credits.filter((c) => c.role === 'narrator'),
		translators: credits.filter((c) => c.role === 'translator')
	};
}

/** `Mary Shelley, Percy Shelley`; falls back to nothing when empty. */
export function joinNames(credits: ContributorInfo[]): string {
	return credits.map((c) => c.name).join(', ');
}

/** `Ann, Bob`: names as one line. */
export function joinText(names: string[]): string {
	return names.join(', ');
}

/** `Series Name #2` (the index can be fractional). */
export function seriesLabel(series: { name: string; index?: number | null }): string {
	return series.index === null || series.index === undefined
		? series.name
		: `${series.name} #${series.index}`;
}

/** A stable hue (0-359) from a text, for cover placeholders. */
export function hueFromText(text: string): number {
	let hash = 0;
	for (let i = 0; i < text.length; i += 1) {
		hash = (hash * 31 + text.charCodeAt(i)) >>> 0;
	}
	return hash % 360;
}

/** `45 seconds`, `2 minutes`, `1 hour`: a wait time for people. */
export function waitText(seconds: number): string {
	const s = Math.max(1, Math.ceil(seconds));
	if (s < 90) return `${s} second${s === 1 ? '' : 's'}`;
	const minutes = Math.ceil(s / 60);
	if (minutes < 90) return `${minutes} minute${minutes === 1 ? '' : 's'}`;
	const hours = Math.ceil(minutes / 60);
	return `${hours} hour${hours === 1 ? '' : 's'}`;
}

/** A sentence for an error, for the person using the page. */
export function errorMessage(error: unknown): string {
	if (error instanceof ApiError) {
		if (error.status === 0) return 'Cannot reach the server. Check your connection and try again.';
		if (error.status === 429) {
			return error.retryAfter === null
				? 'Too many attempts. Wait a little and try again.'
				: `Too many attempts. Try again in ${waitText(error.retryAfter)}.`;
		}
		if (error.status === 503) {
			return error.retryAfter === null
				? 'The server is busy. Try again in a moment.'
				: `The server is busy. Try again in ${waitText(error.retryAfter)}.`;
		}
		return error.message;
	}
	return error instanceof Error ? error.message : String(error);
}

/** Message for a failed login (a 401 is a wrong username or password). */
export function loginErrorMessage(error: unknown): string {
	if (error instanceof ApiError && error.status === 401) return 'Wrong username or password.';
	return errorMessage(error);
}

/** Message for a failed password change (403 `wrong_password`). */
export function passwordErrorMessage(error: unknown): string {
	if (error instanceof ApiError && error.code === 'wrong_password') {
		return 'The current password is wrong.';
	}
	return errorMessage(error);
}

/** What merging the duplicate books did, in words. */
export function linkSummary(report: { merged_works: number; kept_apart: number }): string {
	const merged =
		report.merged_works === 0
			? 'Nothing to merge.'
			: `Merged ${report.merged_works} ${report.merged_works === 1 ? 'duplicate' : 'duplicates'}.`;
	if (report.kept_apart === 0) return merged;
	const groups = report.kept_apart === 1 ? 'group of look-alikes' : 'groups of look-alikes';
	return `${merged} ${report.kept_apart} ${groups} left for you to check.`;
}

/** Counts of a scan summary as `label: number` pairs (unknown shapes show what is numeric). */
export function summaryCounts(
	summary: Record<string, unknown> | string | null
): [string, number][] {
	if (summary === null || typeof summary !== 'object') return [];
	return Object.entries(summary)
		.filter((entry): entry is [string, number] => typeof entry[1] === 'number')
		.map(([key, value]) => [key.replaceAll('_', ' '), value]);
}
