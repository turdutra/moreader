// The player's small rules (ADR 0039, slice 1), without the audio element and without IO. The same
// numbers and rules as the app's PlaybackRules.kt.

import { chapterIndexAt, clampPosition, currentSectionEnd } from './timeline';
import type { Chapter, Timeline } from './timeline';

// ---- going back a little after a pause ----

/** How far to go back after a pause of `pauseMs`. */
export function rewindSeconds(pauseMs: number): number {
	if (pauseMs < 10_000) return 0;
	if (pauseMs < 60_000) return 3;
	if (pauseMs < 5 * 60_000) return 10;
	if (pauseMs < 30 * 60_000) return 20;
	return 30;
}

/** A position further than this from where the pause was noted was moved: nothing is taken back. */
export const MOVED_S = 2;

/**
 * Where playing goes on, at `positionS` after a pause noted at `markS` `pauseMs` ago, of which
 * `alreadyS` were taken back then. Never before `chapterStartS`; null when nothing changes.
 */
export function rewindTarget(
	positionS: number,
	markS: number,
	alreadyS: number,
	pauseMs: number,
	chapterStartS: number
): number | null {
	if (Math.abs(positionS - markS) > MOVED_S) return null;
	const back = rewindSeconds(pauseMs) - alreadyS;
	if (back <= 0) return null;
	const target = Math.max(chapterStartS, positionS - back);
	return target < positionS - 0.1 ? target : null;
}

// ---- jumps that can be undone ----

/** A move this long is a jump however it was made. */
export const LONG_JUMP_S = 60;
/** Jumps this close after each other are one search for a place: "Back to" stays where it began. */
export const SERIES_MS = 10_000;
/** The offer goes after this much listening at the new place. */
export const OFFER_MS = 60_000;

/** `explicit`: to a chapter, a bookmark or along the bar, not with the skip buttons. */
export function isJump(fromS: number, toS: number, explicit: boolean): boolean {
	return Math.abs(toS - fromS) > (explicit ? 1 : LONG_JUMP_S);
}

// ---- the sleep timer ----

/** The volume fades out over this long before the timer fires. */
export const FADE_MS = 15_000;
/** From this long after the timer fired, "play" does not start it again any more. */
export const AFTER_MS = 30_000;
/** A restarted chapter timer with less than this (of listening) left waits for the next chapter. */
export const LAST_SECONDS_MS = 30_000;

/** Where the place goes back to when the timer fired at `positionS`: by the fade, in the chapter. */
export function backFrom(positionS: number, speed: number, chapterStartS: number): number {
	return Math.max(chapterStartS, positionS - (FADE_MS / 1000) * speed);
}

/**
 * The end a restarted "end of chapter" timer waits for: this chapter's, or the next one's when this
 * one is about to end (it just fired there and went back by the fade).
 */
export function restartEnd(
	timeline: Timeline,
	chapters: Chapter[],
	positionS: number,
	speed: number
): number {
	const end = currentSectionEnd(timeline, chapters, positionS);
	if (((end - positionS) * 1000) / speed > LAST_SECONDS_MS) return end;
	return currentSectionEnd(timeline, chapters, clampPosition(timeline, end + 0.5));
}

/** Where the chapter at `positionS` starts (0 without chapters). */
export function chapterStartAt(chapters: Chapter[], positionS: number): number {
	return chapters[chapterIndexAt(chapters, positionS)]?.start_s ?? 0;
}
