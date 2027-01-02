// Time left (ADR 0039, slice 3): from the median of the last pages this browser turned, per kind
// of book. The app's `data/reading/Pace.kt` has the same rules.
import { t } from '../i18n/index.svelte';

export type ReadingKind = 'epub' | 'pdf' | 'comic';

export const MAX_SAMPLES = 50;
/** Nothing is said before this many pages. */
export const MIN_SAMPLES = 5;

type Store = Pick<Storage, 'getItem' | 'setItem'> | null;

const paceKey = (kind: ReadingKind) => `moreader.pace.${kind}`;
const SHOW_KEY = 'moreader.reading.timeLeft';

export function browserStorage(): Storage | null {
	try {
		return typeof localStorage === 'undefined' ? null : localStorage;
	} catch {
		return null;
	}
}

function samples(storage: Store, kind: ReadingKind): number[] {
	try {
		const list: unknown = JSON.parse(storage?.getItem(paceKey(kind)) ?? '[]');
		return Array.isArray(list) ? list.filter((n) => typeof n === 'number' && n > 0) : [];
	} catch {
		return [];
	}
}

export function addSample(storage: Store, kind: ReadingKind, seconds: number): void {
	const list = [...samples(storage, kind), seconds].slice(-MAX_SAMPLES);
	try {
		storage?.setItem(paceKey(kind), JSON.stringify(list));
	} catch {
		// private mode or a full disk
	}
}

/** Seconds per page (the median), or null with too few pages. */
export function pace(storage: Store, kind: ReadingKind): number | null {
	const list = samples(storage, kind).sort((a, b) => a - b);
	if (list.length < MIN_SAMPLES) return null;
	const half = Math.floor(list.length / 2);
	return list.length % 2 ? list[half] : (list[half - 1] + list[half]) / 2;
}

export function showTimeLeft(storage: Store): boolean {
	try {
		return storage?.getItem(SHOW_KEY) !== 'off';
	} catch {
		return true;
	}
}

export function setShowTimeLeft(storage: Store, on: boolean): void {
	try {
		storage?.setItem(SHOW_KEY, on ? 'on' : 'off');
	} catch {
		// private mode or a full disk
	}
}

/** "12 min", "1 h 20 min", or whole hours from three hours on. */
export function duration(seconds: number): string {
	const minutes = Math.max(1, Math.round(seconds / 60));
	if (minutes < 60) return t('common.minutesShort', { minutes });
	if (minutes >= 180 || minutes % 60 === 0) {
		return t('common.durationHours', { hours: Math.round(minutes / 60) });
	}
	return t('common.durationHoursMinutes', {
		hours: Math.floor(minutes / 60),
		minutes: minutes % 60
	});
}

/**
 * The line beside the place, or null when there is nothing to say. `chapter` and `book` are the
 * pages left, null when not known; `perPage` is [`pace`].
 */
export function timeLeft(
	perPage: number | null,
	chapter: number | null,
	book: number | null
): string | null {
	if (perPage === null) return null;
	const time = (pages: number | null) =>
		pages !== null && pages > 0 ? duration(pages * perPage) : null;
	const [c, b] = [time(chapter), time(book)];
	if (c && b) return t('common.timeLeftChapterBook', { chapter: c, book: b });
	if (c) return t('common.timeLeftChapter', { time: c });
	return b ? t('common.timeLeftBook', { time: b }) : null;
}
