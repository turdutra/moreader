// An audiobook with several files plays as ONE timeline: position 0 is the start of the first
// file and the total is the sum of the durations. Pure math, no audio element.

import { t } from '../i18n/index.svelte';

export interface TrackInput {
	id: number;
	/** Length in seconds; null or 0 when the scanner could not read it. */
	duration_s: number | null;
}

export interface Timeline {
	ids: number[];
	/** Seconds per track (0 when unknown, until the player learns it from the file). */
	durations: number[];
	/** Start of each track on the timeline. */
	offsets: number[];
	/** Sum of the durations. */
	total: number;
}

function usable(seconds: number | null | undefined): number {
	return typeof seconds === 'number' && Number.isFinite(seconds) && seconds > 0 ? seconds : 0;
}

export function buildTimeline(tracks: TrackInput[]): Timeline {
	const durations = tracks.map((t) => usable(t.duration_s));
	return fromDurations(
		tracks.map((t) => t.id),
		durations
	);
}

function fromDurations(ids: number[], durations: number[]): Timeline {
	const offsets: number[] = [];
	let total = 0;
	for (const d of durations) {
		offsets.push(total);
		total += d;
	}
	return { ids, durations, offsets, total };
}

/** The timeline after the player learned the real length of one track. */
export function withDuration(timeline: Timeline, index: number, seconds: number): Timeline {
	if (index < 0 || index >= timeline.ids.length) return timeline;
	const next = usable(seconds);
	if (next === 0 || next === timeline.durations[index]) return timeline;
	const durations = [...timeline.durations];
	durations[index] = next;
	return fromDurations(timeline.ids, durations);
}

export function clampPosition(timeline: Timeline, position: number): number {
	if (!Number.isFinite(position)) return 0;
	return Math.min(Math.max(0, position), timeline.total);
}

/**
 * The track a timeline position falls in, and the offset inside that track. A position on the
 * boundary belongs to the next track; a position at or past the end is the end of the last one.
 * Tracks with an unknown length (0) are skipped, unless every length is unknown.
 */
export function locate(timeline: Timeline, position: number): { index: number; offset: number } {
	const n = timeline.ids.length;
	if (n === 0) return { index: 0, offset: 0 };
	const p = clampPosition(timeline, position);
	if (timeline.total === 0) return { index: 0, offset: Math.max(0, position) || 0 };
	for (let i = 0; i < n; i += 1) {
		const end = timeline.offsets[i] + timeline.durations[i];
		if (timeline.durations[i] > 0 && p < end) return { index: i, offset: p - timeline.offsets[i] };
	}
	let last = n - 1;
	while (last > 0 && timeline.durations[last] === 0) last -= 1;
	return { index: last, offset: timeline.durations[last] };
}

/** The timeline position of `offset` seconds into track `index`. */
export function toPosition(timeline: Timeline, index: number, offset: number): number {
	const start = timeline.offsets[index] ?? 0;
	const length = timeline.durations[index] ?? 0;
	const inside = Number.isFinite(offset)
		? Math.max(0, length > 0 ? Math.min(offset, length) : offset)
		: 0;
	return start + inside;
}

/** `delta` seconds from `position` (negative to rewind), kept inside the book. */
export function skip(timeline: Timeline, position: number, delta: number): number {
	return clampPosition(timeline, position + delta);
}

export interface Chapter {
	title: string;
	/** Start on the timeline, seconds. */
	start_s: number;
}

/** The chapters that have a start time, in order, from the API rows. */
export function toChapters(
	rows: { title: string; start_s?: number | null }[],
	total: number
): Chapter[] {
	return rows
		.filter((r): r is { title: string; start_s: number } => typeof r.start_s === 'number')
		.map((r) => ({ title: r.title, start_s: r.start_s }))
		.filter((c) => c.start_s >= 0 && (total <= 0 || c.start_s < total))
		.sort((a, b) => a.start_s - b.start_s);
}

/**
 * A book with several files but no chapter list: each file is a chapter, so "next chapter" and the
 * "end of chapter" sleep timer still do something sensible. Files of unknown length are left out.
 */
export function tracksAsChapters(timeline: Timeline, titles: string[]): Chapter[] {
	const chapters: Chapter[] = [];
	for (let i = 0; i < timeline.ids.length; i += 1) {
		if (timeline.durations[i] > 0) {
			chapters.push({
				title: titles[i] || t('web.player.part', { number: i + 1 }),
				start_s: timeline.offsets[i]
			});
		}
	}
	return chapters;
}

/** Index of the chapter that contains `position`, or -1 when there are none (or before the first). */
export function chapterIndexAt(chapters: Chapter[], position: number): number {
	let found = -1;
	for (let i = 0; i < chapters.length; i += 1) {
		if (chapters[i].start_s <= position + 0.001) found = i;
		else break;
	}
	return found;
}

/** Where chapter `index` ends: the start of the next one, or the end of the book. */
export function chapterEnd(chapters: Chapter[], index: number, total: number): number {
	return index + 1 < chapters.length ? chapters[index + 1].start_s : total;
}

/**
 * The end of what is playing now, for the "end of chapter" sleep timer: the end of the current
 * chapter, or (a book without chapters) the end of the current file.
 */
export function currentSectionEnd(
	timeline: Timeline,
	chapters: Chapter[],
	position: number
): number {
	const c = chapterIndexAt(chapters, position);
	if (c >= 0) return chapterEnd(chapters, c, timeline.total);
	const { index } = locate(timeline, position);
	return (timeline.offsets[index] ?? 0) + (timeline.durations[index] ?? 0);
}

/**
 * Where to start playing: the saved position, unless the book was finished (or the position is
 * nonsense), then the beginning.
 */
export function resumePosition(
	timeline: Timeline,
	saved: { position_s?: number | null; percent?: number } | null
): number {
	if (!saved || saved.position_s === null || saved.position_s === undefined) return 0;
	if ((saved.percent ?? 0) >= 99) return 0;
	const p = clampPosition(timeline, saved.position_s);
	return timeline.total > 0 && p >= timeline.total - 1 ? 0 : p;
}
