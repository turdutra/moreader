// What a clipping is called, where it opens, and what the reader makes of it. Pure.
import type { ClippingInfo, CreateClipping } from '../api/journal';
import { formatClock } from '../format';
import { t } from '../i18n/index.svelte';
import { parseLocator, type Locator } from '../reader/locator';
import { isWholePage } from './rect';
import type { ClippingRect } from '../api/journal';

export const DEFAULT_SPAN_S = 30;
export const SPAN_CHOICES = [15, 30, 60, 120] as const;

/** "Page 3", "1:02:03 – 1:02:33", or the chapter and percent of a quote. */
export function clippingPlace(c: ClippingInfo): string {
	if (c.kind === 'moment' && typeof c.position_s === 'number') {
		const from = formatClock(c.position_s);
		return c.span_s ? `${from} – ${formatClock(c.position_s + c.span_s)}` : from;
	}
	if (typeof c.page_index === 'number') return t('common.page', { page: c.page_index + 1 });
	const locator = parseLocator(c.locator);
	const l = locator?.locations;
	const percent =
		l?.totalProgression !== undefined ? `${Math.round(l.totalProgression * 100)}%` : '';
	return [locator?.title, percent].filter(Boolean).join(' · ') || t('common.unknownPlace');
}

/** The reader's address of a clipping, or null when its file is gone. */
export function readerHref(c: ClippingInfo): string | null {
	return typeof c.item_id === 'number'
		? `/read/${c.item_id}?clipping=${encodeURIComponent(c.id)}`
		: null;
}

/** Where a reader goes for a clipping. */
export interface Spot {
	id: string;
	/** Quotes and image regions of ebooks. */
	locator: Locator | null;
	/** Pages and regions of comics and PDFs, 0 is the first. */
	page: number | null;
	rect: ClippingRect | null;
	/** Moments: where playing starts, and how long the moment is. */
	position: number | null;
	span: number;
}

export function spotOf(c: ClippingInfo): Spot {
	return {
		id: c.id,
		locator: parseLocator(c.locator),
		page: typeof c.page_index === 'number' ? c.page_index : null,
		rect: c.rect ?? null,
		position: typeof c.position_s === 'number' ? Math.max(0, c.position_s) : null,
		span: c.span_s ?? DEFAULT_SPAN_S
	};
}

/** A page of a comic or PDF: the whole of it is a page, a part of it a region. */
export function pageClipping(pageIndex: number, rect: ClippingRect, note?: string): CreateClipping {
	const whole = isWholePage(rect);
	return {
		kind: whole ? 'page' : 'region',
		page_index: pageIndex,
		...(whole ? {} : { rect }),
		...(note?.trim() ? { note: note.trim() } : {})
	};
}

/** The last `span` seconds: what was just heard. */
export function momentClipping(nowS: number, span: number, note?: string): CreateClipping {
	const position = Math.max(0, Math.round((nowS - span) * 10) / 10);
	return {
		kind: 'moment',
		position_s: position,
		span_s: span,
		...(note?.trim() ? { note: note.trim() } : {})
	};
}
