// The arithmetic of the PDF reader: page numbers, zoom steps and the scale that fits a page into a
// box. Pure, so it is tested without a browser.

export type FitMode = 'width' | 'page' | 'custom';

/** Zoom levels the + and - buttons step through (1 = 100%). */
export const ZOOM_STEPS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4] as const;

export function clampPage(page: number, pages: number): number {
	if (!Number.isFinite(page) || pages < 1) return 1;
	return Math.min(pages, Math.max(1, Math.floor(page)));
}

/** A page typed into the box: "12", " 12 "; null for anything else. */
export function parsePageInput(text: string, pages: number): number | null {
	const t = text.trim();
	if (!/^\d{1,6}$/.test(t)) return null;
	const n = Number(t);
	return n >= 1 && n <= pages ? n : null;
}

/** The scale at which a page of `pageW` x `pageH` points fills a `boxW` x `boxH` box. */
export function fitScale(
	pageW: number,
	pageH: number,
	boxW: number,
	boxH: number,
	fit: FitMode,
	zoom: number
): number {
	if (!(pageW > 0) || !(pageH > 0)) return 1;
	if (fit === 'custom') return zoom;
	const byWidth = boxW / pageW;
	if (fit === 'width') return byWidth > 0 ? byWidth : 1;
	const byHeight = boxH / pageH;
	const scale = Math.min(byWidth, byHeight);
	return scale > 0 ? scale : 1;
}

/** The next zoom level above (`dir` 1) or below (`dir` -1) the current scale. */
export function nextZoom(current: number, dir: 1 | -1): number {
	const eps = 0.001;
	if (dir === 1)
		return ZOOM_STEPS.find((z) => z > current + eps) ?? ZOOM_STEPS[ZOOM_STEPS.length - 1];
	for (let i = ZOOM_STEPS.length - 1; i >= 0; i -= 1) {
		if (ZOOM_STEPS[i] < current - eps) return ZOOM_STEPS[i];
	}
	return ZOOM_STEPS[0];
}

/**
 * The scale to give the canvas so that it stays below `maxPixels` (a huge canvas fails or freezes
 * the tab, mostly on phones): the wanted scale, lowered if needed.
 */
export function limitScaleToPixels(
	pageW: number,
	pageH: number,
	scale: number,
	devicePixelRatio: number,
	maxPixels: number
): number {
	const pixels = pageW * scale * devicePixelRatio * (pageH * scale * devicePixelRatio);
	if (pixels <= maxPixels) return scale;
	return scale * Math.sqrt(maxPixels / pixels);
}
