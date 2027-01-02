// What of a comic page is shown (ADR 0039 slice 8): borders cut off, wide pages split, colours, and the next
// volume made ready. The twin of PageBox.kt and PageTone.kt of the Android app: both are checked against
// fixtures/comic-view.json. Places on a page (clippings, outlines) are always those of the whole page: `toShown`
// and `toWhole` convert. Pure, except `lookAtPage` and `PageLooks`.

/** A rectangle on a page, as fractions of the whole page. */
export interface PageBox {
	x: number;
	y: number;
	w: number;
	h: number;
}

export const WHOLE: PageBox = { x: 0, y: 0, w: 1, h: 1 };

export function isWhole(box: PageBox): boolean {
	return box.x <= 0 && box.y <= 0 && box.w >= 1 && box.h >= 1;
}

/** A side is never cut by more than this share of the page. */
const MAX_CUT = 0.25;
/** With less of the page than this left between the borders it is a blank or a title page: it stays whole. */
const MIN_CONTENT = 0.2;
/** How far a channel may be from the border's colour: scan noise and JPEG artefacts. */
const TOLERANCE = 40;
/** This share of a line may differ and the line is still border. */
const SPECKS = 0.01;

/**
 * What is left of a page once its borders of one even colour (white, black, paper) are taken off. `data` is
 * the RGBA of a small copy of the whole page. Each side is looked at by itself.
 */
export function findContent(data: ArrayLike<number>, width: number, height: number): PageBox {
	if (width < 8 || height < 8 || data.length < width * height * 4) return WHOLE;
	const top = borderLines(data, height, width, (line, i) => line * width + i);
	const bottom = borderLines(data, height, width, (line, i) => (height - 1 - line) * width + i);
	const rows = height - top - bottom;
	if (rows <= 0) return WHOLE;
	const left = borderLines(data, width, rows, (line, i) => (top + i) * width + line);
	const right = borderLines(data, width, rows, (line, i) => (top + i) * width + width - 1 - line);
	const columns = width - left - right;
	if (columns <= 0 || columns * rows < MIN_CONTENT * width * height) return WHOLE;
	const l = Math.min(left, Math.floor(width * MAX_CUT));
	const r = Math.min(right, Math.floor(width * MAX_CUT));
	const t = Math.min(top, Math.floor(height * MAX_CUT));
	const b = Math.min(bottom, Math.floor(height * MAX_CUT));
	return {
		x: l / width,
		y: t / height,
		w: (width - l - r) / width,
		h: (height - t - b) / height
	};
}

/** How many of the `lines`, counted from one edge, are border. */
function borderLines(
	data: ArrayLike<number>,
	lines: number,
	length: number,
	at: (line: number, i: number) => number
): number {
	const [r, g, b] = [0, 1, 2].map((channel) => {
		const values = new Uint8Array(length);
		for (let i = 0; i < length; i += 1) values[i] = data[at(0, i) * 4 + channel];
		values.sort();
		return values[Math.ceil(length / 2) - 1];
	});
	// Only white, black and paper are borders: a page that fades into blue is art.
	const luma = Math.floor((r * 299 + g * 587 + b * 114) / 1000);
	if ((luma >= 65 && luma <= 149) || Math.max(r, g, b) - Math.min(r, g, b) > 80) return 0;
	const allowed = Math.floor(length * SPECKS);
	let line = 0;
	for (; line < lines; line += 1) {
		let other = 0;
		for (let i = 0; i < length; i += 1) {
			const p = at(line, i) * 4;
			const off = Math.max(
				Math.abs(data[p] - r),
				Math.abs(data[p + 1] - g),
				Math.abs(data[p + 2] - b)
			);
			if (off > TOLERANCE && ++other > allowed) return line;
		}
	}
	return line;
}

/** A page this many times as wide as high is two pages in one. */
const WIDE = 1.2;

/** Whether a page of this shape (width over height) is split in two. */
export function isWide(aspect: number | null | undefined): boolean {
	return typeof aspect === 'number' && aspect >= WIDE - 1e-4;
}

/** The half of `box` read first (`second` false) or second: right to left reads the right half first. */
export function halfBox(box: PageBox, second: boolean, rtl: boolean): PageBox {
	const half = box.w / 2;
	return { x: second !== rtl ? box.x + half : box.x, y: box.y, w: half, h: box.h };
}

/** Where a rectangle of the whole page is on the part `view` that is shown; null when none of it is there. */
export function toShown(rect: PageBox, view: PageBox): PageBox | null {
	const x0 = Math.max(rect.x, view.x);
	const y0 = Math.max(rect.y, view.y);
	const x1 = Math.min(rect.x + rect.w, view.x + view.w);
	const y1 = Math.min(rect.y + rect.h, view.y + view.h);
	if (x1 <= x0 || y1 <= y0) return null;
	return {
		x: (x0 - view.x) / view.w,
		y: (y0 - view.y) / view.h,
		w: (x1 - x0) / view.w,
		h: (y1 - y0) / view.h
	};
}

/** The other way: a rectangle on the part `view` as one of the whole page. */
export function toWhole(rect: PageBox, view: PageBox): PageBox {
	return {
		x: view.x + rect.x * view.w,
		y: view.y + rect.y * view.h,
		w: rect.w * view.w,
		h: rect.h * view.h
	};
}

/** Whether the middle of `rect` (of the whole page) is in the half of `content` read second. */
export function isInSecondHalf(rect: PageBox, content: PageBox, rtl: boolean): boolean {
	return rect.x + rect.w / 2 > content.x + content.w / 2 !== rtl;
}

/** Brightness, warmth and grey as a CSS filter, drawn over the decoded image; null: nothing to change. */
export function toneFilter(brightness: number, warmth: number, grey: boolean): string | null {
	const parts: string[] = [];
	if (grey) parts.push('grayscale(1)');
	if (brightness !== 100) parts.push(`brightness(${brightness / 100})`);
	// Warmth 100 is half of `sepia()`: more would wash the colours out.
	if (warmth > 0) parts.push(`sepia(${Math.min(100, warmth) / 200})`);
	return parts.length ? parts.join(' ') : null;
}

/** The size (CSS px) of a part of a page of shape `aspect`, fitted as the reader's fit asks. */
export function fitView(
	fit: 'width' | 'height' | 'original',
	stageWidth: number,
	stageHeight: number,
	across: number,
	zoom: number,
	aspect: number,
	naturalWidth: number
): { width: number; height: number } {
	const share = (stageWidth * zoom) / across;
	if (fit === 'original') {
		const width = naturalWidth * zoom;
		return { width, height: width / aspect };
	}
	const width = fit === 'width' ? share : Math.min(share, stageHeight * zoom * aspect);
	return { width, height: width / aspect };
}

/** What was seen on a small copy of a page: its shape, and what is left of it without its borders. */
export interface PageLook {
	aspect: number;
	content: PageBox;
}

const SMALL_PX = 256;

/** Look at a loaded image: it is decoded small away from the main thread, then read through a canvas. */
export async function lookAtPage(url: string): Promise<PageLook | null> {
	const image = new Image();
	image.src = url;
	await image.decode();
	const { naturalWidth: w, naturalHeight: h } = image;
	if (!w || !h) return null;
	const k = Math.min(1, SMALL_PX / Math.max(w, h));
	const width = Math.max(1, Math.round(w * k));
	const height = Math.max(1, Math.round(h * k));
	const small = await createImageBitmap(image, {
		resizeWidth: width,
		resizeHeight: height,
		resizeQuality: 'medium'
	});
	const canvas = document.createElement('canvas');
	canvas.width = width;
	canvas.height = height;
	const context = canvas.getContext('2d', { willReadFrequently: true });
	if (!context) return null;
	context.drawImage(small, 0, 0);
	small.close();
	return {
		aspect: w / h,
		content: findContent(context.getImageData(0, 0, width, height).data, width, height)
	};
}

/** What was seen is kept as long as the page is open in the browser (bounded), and looked at once. */
export class PageLooks {
	readonly #seen = new Map<string, Promise<PageLook | null>>();
	readonly #limit: number;
	readonly #look: (url: string) => Promise<PageLook | null>;

	constructor(limit = 2000, look = lookAtPage) {
		this.#limit = limit;
		this.#look = look;
	}

	get(key: string, url: string): Promise<PageLook | null> {
		let found = this.#seen.get(key);
		if (!found) {
			// A page that could not be looked at may be asked about again.
			found = this.#look(url).catch(() => {
				this.#seen.delete(key);
				return null;
			});
			this.#seen.set(key, found);
			while (this.#seen.size > this.#limit)
				this.#seen.delete(this.#seen.keys().next().value as string);
		}
		return found;
	}
}

export const pageLooks = new PageLooks();

/** Pages left at which the next volume is made ready. */
export const END_PAGES = 3;

/** Whether the browser may fetch what nobody asked for yet: online, and not saving data. */
export function mayFetchAhead(
	nav: { onLine?: boolean; connection?: { saveData?: boolean } } | undefined
): boolean {
	return !!nav && nav.onLine !== false && !nav.connection?.saveData;
}

/** The page list of a volume got ready before it is opened; each is asked for once, and handed over once. */
export class NextVolume<T> {
	readonly #asked = new Set<number>();
	readonly #ready = new Map<number, T>();

	async prepare(itemId: number, may: boolean, list: () => Promise<T>): Promise<T | null> {
		if (!may || this.#asked.has(itemId)) return null;
		this.#asked.add(itemId);
		try {
			const got = await list();
			this.#ready.set(itemId, got);
			return got;
		} catch {
			this.#asked.delete(itemId);
			return null;
		}
	}

	take(itemId: number): T | null {
		const got = this.#ready.get(itemId) ?? null;
		this.#ready.delete(itemId);
		return got;
	}
}
