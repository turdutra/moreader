// A free-crop rectangle of a page (ADR 0023): fractions 0 to 1 from the top left. Pure.
import type { ClippingRect } from '../api/journal';

export const WHOLE_PAGE: ClippingRect = { x: 0, y: 0, w: 1, h: 1 };

/** A side shorter than this (a fraction of the page) is a slip of the finger, not a region. */
export const MIN_SIDE = 0.02;

export interface Point {
	x: number;
	y: number;
}

const unit = (n: number) => (Number.isFinite(n) ? Math.min(1, Math.max(0, n)) : 0);
const round = (n: number) => Math.round(n * 10000) / 10000;

/** A pointer position as fractions of the box it is over (clamped inside it). */
export function pointIn(
	client: { x: number; y: number },
	box: { left: number; top: number; width: number; height: number }
): Point {
	return {
		x: unit((client.x - box.left) / box.width),
		y: unit((client.y - box.top) / box.height)
	};
}

/** The rectangle between two corners, in any direction; null when it is too small to mean one. */
export function rectFromDrag(a: Point, b: Point): ClippingRect | null {
	const x = round(Math.min(unit(a.x), unit(b.x)));
	const y = round(Math.min(unit(a.y), unit(b.y)));
	const w = round(Math.max(unit(a.x), unit(b.x)) - x);
	const h = round(Math.max(unit(a.y), unit(b.y)) - y);
	return w >= MIN_SIDE && h >= MIN_SIDE ? { x, y, w, h } : null;
}

/** Move a rectangle without leaving the page. */
export function moveRect(rect: ClippingRect, dx: number, dy: number): ClippingRect {
	return {
		...rect,
		x: round(Math.min(Math.max(0, rect.x + dx), 1 - rect.w)),
		y: round(Math.min(Math.max(0, rect.y + dy), 1 - rect.h))
	};
}

/** Change a side by `dx`, `dy` (the bottom right corner), keeping at least the minimum. */
export function resizeRect(rect: ClippingRect, dx: number, dy: number): ClippingRect {
	return {
		...rect,
		w: round(Math.min(Math.max(MIN_SIDE, rect.w + dx), 1 - rect.x)),
		h: round(Math.min(Math.max(MIN_SIDE, rect.h + dy), 1 - rect.y))
	};
}

/** The whole page is saved as a page, not as a region. */
export function isWholePage(rect: ClippingRect): boolean {
	return rect.x <= 0.005 && rect.y <= 0.005 && rect.w >= 0.99 && rect.h >= 0.99;
}

export interface CropStyle {
	/** `width / height` of the frame. */
	aspect: number;
	/** Percentages of the frame: the image's width and its offset. */
	width: number;
	left: number;
	top: number;
}

/** How to show only `rect` of an image of `naturalWidth` x `naturalHeight` in a frame. */
export function cropStyle(
	rect: ClippingRect,
	naturalWidth: number,
	naturalHeight: number
): CropStyle {
	const w = Math.max(MIN_SIDE, rect.w);
	const h = Math.max(MIN_SIDE, rect.h);
	return {
		aspect: (w * naturalWidth) / (h * naturalHeight),
		width: 100 / w,
		left: (-rect.x / w) * 100,
		top: (-rect.y / h) * 100
	};
}

/** Where an image drawn with `object-fit: contain` really is inside its box. */
export function containBox(
	box: { width: number; height: number },
	naturalWidth: number,
	naturalHeight: number
): { left: number; top: number; width: number; height: number } {
	if (!(naturalWidth > 0 && naturalHeight > 0)) return { left: 0, top: 0, ...box };
	const scale = Math.min(box.width / naturalWidth, box.height / naturalHeight);
	const width = naturalWidth * scale;
	const height = naturalHeight * scale;
	return { left: (box.width - width) / 2, top: (box.height - height) / 2, width, height };
}
