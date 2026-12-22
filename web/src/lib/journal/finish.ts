// When a book was finished, in words (the line of a Journal card), and what the editor of those
// dates sends. Pure.
import type { PastReadRequest } from '../api/journal';
import type { ReadInfo, UpdateReadRequest } from '../api/reviews';
import { formatDate, isValidDate, monthShort } from '../dates';
import { locale, t } from '../i18n/index.svelte';

/** "March 2026" (`março de 2026`). */
function monthAndYear(date: string): string {
	const tag = locale() === 'en' ? 'en-US' : locale();
	return new Intl.DateTimeFormat(tag, { month: 'long', year: 'numeric', timeZone: 'UTC' }).format(
		new Date(`${date}T00:00:00Z`)
	);
}

/** The start date, without the year when it is the year of `end`. */
function startText(start: string, end: string): string {
	if (start.slice(0, 4) !== end.slice(0, 4)) return formatDate(start);
	const day = new Date(`${start}T00:00:00Z`);
	return locale() === 'en'
		? `${day.getUTCDate()} ${monthShort(day.getUTCMonth() + 1)}`
		: new Intl.DateTimeFormat(locale(), {
				day: 'numeric',
				month: 'short',
				timeZone: 'UTC'
			}).format(day);
}

/**
 * The line of a finished read, or null when there is no finish date to show (none yet, or an
 * unknown one): the card then asks for it.
 */
export function finishLine(read: ReadInfo | null): string | null {
	if (!read || read.status !== 'finished' || read.date_precision === 'unknown') return null;
	const end = read.finished_on;
	if (!end || !isValidDate(end)) return null;
	const start = read.started_on && isValidDate(read.started_on) ? read.started_on : null;
	const started = start ? startText(start, end) : null;
	if (read.date_precision === 'month') {
		const month = monthAndYear(end);
		return started
			? t('common.finishedInStarted', { month, started })
			: t('common.finishedIn', { month });
	}
	const date = formatDate(end);
	return started
		? t('common.finishedStarted', { date, started })
		: t('common.finishedOn', { date });
}

/** The same for a read that was given up: null without its end date. */
export function abandonedLine(read: ReadInfo): string | null {
	const end = read.finished_on;
	if (read.date_precision === 'unknown' || !end || !isValidDate(end)) return null;
	const start = read.started_on && isValidDate(read.started_on) ? read.started_on : null;
	const started = start ? startText(start, end) : null;
	if (read.date_precision === 'month') {
		const month = monthAndYear(end);
		return started
			? t('common.abandonedInStarted', { month, started })
			: t('common.abandonedIn', { month });
	}
	const date = formatDate(end);
	return started
		? t('common.abandonedStarted', { date, started })
		: t('common.abandonedOn', { date });
}

/** The statuses whose dates a card edits. */
export type ClosedStatus = 'finished' | 'abandoned';

export type FinishMode = 'day' | 'month' | 'unknown';

/** What the editor holds: `date` for a day, `month` (`YYYY-MM`) for a month. */
export interface FinishForm {
	mode: FinishMode;
	date: string;
	month: string;
	/** Empty: no start date. */
	started: string;
}

export function finishForm(read: ReadInfo | null, today: string): FinishForm {
	const closed = read?.status === 'finished' || read?.status === 'abandoned';
	const end = closed ? (read.finished_on ?? '') : '';
	const precision = closed ? (read.date_precision ?? 'day') : 'day';
	return {
		mode: precision,
		date: end || today,
		month: (end || today).slice(0, 7),
		started: read?.started_on ?? ''
	};
}

/** What is wrong with the form, or null. */
export function finishError(form: FinishForm, today: string): string | null {
	if (form.mode === 'unknown') return null;
	const end = form.mode === 'day' ? form.date : `${form.month}-01`;
	if (!isValidDate(end) || end > today) return t('web.history.badFinish');
	if (!form.started) return null;
	if (!isValidDate(form.started)) return t('web.history.badStart');
	const late =
		form.mode === 'day' ? form.started > end : form.started.slice(0, 7) > end.slice(0, 7);
	return late ? t('web.history.finishBeforeStart') : null;
}

/** The change of an existing read, which keeps its status. */
export function finishPatch(
	form: FinishForm,
	status: ClosedStatus = 'finished'
): UpdateReadRequest {
	// Only a finished read can be of unknown date.
	if (form.mode === 'unknown') return { status: 'finished', date_precision: 'unknown' };
	return {
		status,
		finished_on: form.mode === 'day' ? form.date : `${form.month}-01`,
		started_on: form.started || null,
		date_precision: form.mode
	};
}

/**
 * For a review without a read ("I read this before"): when it was read, and whether that read then
 * needs a change for what this route does not take (a day, a start).
 */
export function pastRead(form: FinishForm): {
	when: Pick<PastReadRequest, 'year' | 'month'>;
	then: UpdateReadRequest | null;
} {
	if (form.mode === 'unknown') return { when: {}, then: null };
	const [year, month] = (form.mode === 'day' ? form.date : form.month).split('-').map(Number);
	const needsMore = form.mode === 'day' || form.started !== '';
	return { when: { year, month }, then: needsMore ? finishPatch(form) : null };
}
