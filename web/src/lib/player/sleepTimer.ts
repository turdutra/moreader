// The sleep timer: pause after 15/30/60 minutes, or at the end of the chapter. Pure state and
// checks; the player calls `sleepDue` on every time update.

import { t } from '../i18n/index.svelte';
import { FADE_MS } from './playbackRules';

export type SleepSpec = { kind: 'minutes'; minutes: number } | { kind: 'chapter' };

export type SleepTimer =
	{ kind: 'minutes'; endsAtMs: number } | { kind: 'chapter'; endPosition: number };

/** The choices the player offers, in minutes. */
export const SLEEP_MINUTES = [15, 30, 60] as const;

/** How close to a chapter's end counts as "at the end" (the time updates arrive a few times a second). */
const END_SLACK_S = 0.4;

/**
 * Start a timer. For the chapter timer pass `sectionEnd`: where the current chapter (or file)
 * ends on the timeline, from `currentSectionEnd`. Null when it cannot be known.
 */
export function startSleep(
	spec: SleepSpec,
	nowMs: number,
	sectionEnd: number | null
): SleepTimer | null {
	if (spec.kind === 'minutes') {
		if (!(spec.minutes > 0)) return null;
		return { kind: 'minutes', endsAtMs: nowMs + spec.minutes * 60_000 };
	}
	if (sectionEnd === null || !Number.isFinite(sectionEnd)) return null;
	return { kind: 'chapter', endPosition: sectionEnd };
}

/** Should playback stop now? */
export function sleepDue(timer: SleepTimer | null, nowMs: number, position: number): boolean {
	if (!timer) return false;
	if (timer.kind === 'minutes') return nowMs >= timer.endsAtMs;
	return position >= timer.endPosition - END_SLACK_S;
}

/**
 * The volume now: 1, falling to 0 over the last `FADE_MS` before the timer fires. A chapter's end
 * is counted in listening time: at 2x its last seconds pass twice as fast.
 */
export function sleepVolume(
	timer: SleepTimer | null,
	nowMs: number,
	position: number,
	speed: number
): number {
	if (!timer) return 1;
	const leftMs =
		timer.kind === 'minutes'
			? timer.endsAtMs - nowMs
			: ((timer.endPosition - position) * 1000) / speed;
	return Math.min(Math.max(leftMs / FADE_MS, 0), 1);
}

/** Milliseconds left on a minutes timer (0 when due); null for the chapter timer or no timer. */
export function sleepRemainingMs(timer: SleepTimer | null, nowMs: number): number | null {
	if (!timer || timer.kind !== 'minutes') return null;
	return Math.max(0, timer.endsAtMs - nowMs);
}

/** `12:05` / `0:45` left on a minutes timer, for the button. */
export function sleepLabel(timer: SleepTimer | null, nowMs: number): string {
	if (!timer) return t('common.sleepTimer');
	if (timer.kind === 'chapter') return t('common.endOfChapter');
	const total = Math.ceil((sleepRemainingMs(timer, nowMs) ?? 0) / 1000);
	const m = Math.floor(total / 60);
	const s = total % 60;
	return `${m}:${String(s).padStart(2, '0')}`;
}
