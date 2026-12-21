// The list of a book's annotations: order, labels, limits and the locators of new ones. Pure.
import { t } from '../i18n/index.svelte';
import type { Annotation, HighlightColor } from '../api/reader2';
import { HIGHLIGHT_COLORS } from '../api/reader2';
import { formatClock } from '../format';
import { PDF_TYPE, clampUnit, parseLocator, type Locator } from '../reader/locator';

/** The server's limits (ADR 0020), in bytes of UTF-8. */
export const MAX_HIGHLIGHT_BYTES = 4 * 1024;
export const MAX_NOTE_BYTES = 10 * 1024;

export const byteLength = (text: string): number => new TextEncoder().encode(text).length;

export function highlightColor(value: unknown): HighlightColor {
	return (HIGHLIGHT_COLORS as readonly unknown[]).includes(value)
		? (value as HighlightColor)
		: 'yellow';
}

/** The CSS custom property of a highlight colour (styles/tokens.css). */
export const colorToken = (color: unknown): string => `--highlight-${highlightColor(color)}`;

function field(locator: unknown, name: string): unknown {
	return typeof locator === 'object' && locator !== null
		? (locator as Record<string, unknown>)[name]
		: undefined;
}

/** The time of an audiobook bookmark in seconds, or null if it is not one. */
export function audioPositionOf(a: Pick<Annotation, 'locator'>): number | null {
	const s = field(a.locator, 'position_s');
	return field(a.locator, 'type') === 'audio' && typeof s === 'number' && Number.isFinite(s)
		? Math.max(0, s)
		: null;
}

/** Where an annotation is, as a number that grows through the book (unknown places go last). */
function orderKey(a: Annotation): number {
	const audio = audioPositionOf(a);
	if (audio !== null) return audio;
	const page = field(a.locator, 'page');
	if (field(a.locator, 'type') === 'comic' && typeof page === 'number') return page;
	const l = parseLocator(a.locator)?.locations;
	return l?.totalProgression ?? l?.position ?? Number.POSITIVE_INFINITY;
}

/** In reading order; at the same place, by chapter position and then oldest first. */
export function sortAnnotations(list: readonly Annotation[]): Annotation[] {
	const inner = (a: Annotation) => parseLocator(a.locator)?.locations?.progression ?? 0;
	return [...list].sort((a, b) => {
		const ka = orderKey(a);
		const kb = orderKey(b);
		if (ka !== kb) return ka < kb ? -1 : 1;
		return inner(a) - inner(b) || a.created_at - b.created_at || a.id.localeCompare(b.id);
	});
}

export function withAnnotation(list: readonly Annotation[], added: Annotation): Annotation[] {
	return sortAnnotations([...list.filter((a) => a.id !== added.id), added]);
}

export function withoutAnnotation(list: readonly Annotation[], id: string): Annotation[] {
	return list.filter((a) => a.id !== id);
}

/** "Page 3", "1:02:03" or "Chapter 2 · 41%". */
export function placeLabel(a: Annotation): string {
	const audio = audioPositionOf(a);
	if (audio !== null) return formatClock(audio);
	const page = field(a.locator, 'page');
	if (field(a.locator, 'type') === 'comic' && typeof page === 'number')
		return t('common.page', { page });
	const locator = parseLocator(a.locator);
	const l = locator?.locations;
	if (locator?.type === PDF_TYPE && l?.position !== undefined)
		return t('common.page', { page: l.position });
	const percent =
		l?.totalProgression !== undefined ? `${Math.round(l.totalProgression * 100)}%` : '';
	return [locator?.title, percent].filter(Boolean).join(' · ') || t('common.unknownPlace');
}

export interface Quote {
	before?: string;
	highlight?: string;
	after?: string;
}

/** The `text` of a locator, keeping only strings. */
export function textOf(a: Pick<Annotation, 'locator'>): Quote {
	const t = field(a.locator, 'text');
	const out: Quote = {};
	for (const key of ['before', 'highlight', 'after'] as const) {
		const v = field(t, key);
		if (typeof v === 'string' && v !== '') out[key] = v;
	}
	return out;
}

export interface TextPosition {
	/** The chapter file, or `pdf`. */
	href: string;
	type: string;
	title?: string | null;
	progression: number;
	totalProgression: number;
	cfi?: string | null;
	/** PDF: the page, 1-based. */
	page?: number;
}

/** A Readium Locator with its `text` (ADR 0020), for a highlight or a bookmark. */
export function annotationLocator(p: TextPosition, text: Quote): Locator {
	const locator: Locator = {
		href: p.href,
		type: p.type,
		locations: {
			progression: clampUnit(p.progression),
			totalProgression: clampUnit(p.totalProgression)
		}
	};
	if (p.title) locator.title = p.title;
	if (p.cfi) locator.locations!.cfi = p.cfi;
	if (p.page !== undefined) locator.locations!.position = p.page;
	if (text.before || text.highlight || text.after) locator.text = { ...text };
	return locator;
}

export function audioBookmarkLocator(positionS: number, fileId?: number | null) {
	return {
		type: 'audio' as const,
		position_s: Math.max(0, Math.round(positionS * 10) / 10),
		...(fileId ? { file_id: fileId } : {})
	};
}
