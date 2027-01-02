// Which pictures of a book open large (ADR 0039 slice 7). The elements come from the sanitized
// chapter only. Pure but for the geometry it asks the elements for.

import type { PageAction } from './pageActions';

/** Smaller than this (CSS pixels, either way) is decoration. */
export const MIN_PICTURE = 48;
/** A picture this wide (of the page) leaves no room to turn pages beside it. */
const WIDE = 0.8;

export interface Picture {
	/** What was found: focus goes back to it. */
	element: Element;
	/** An address the app's own page can show in an `<img>`. */
	src: string;
	alt: string;
}

const local = (el: Element) => el.localName.toLowerCase();

const XLINK = 'http://www.w3.org/1999/xlink';

function hrefOf(el: Element): string | null {
	return el.getAttribute('href') ?? el.getAttributeNS(XLINK, 'href');
}

function text(el: Element | null | undefined): string {
	return (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
}

/** What the book says the picture is. */
function altOf(el: Element, svg: Element | null): string {
	const own = el.getAttribute('alt') ?? el.getAttribute('aria-label') ?? '';
	const title = svg?.querySelector('title') ?? null;
	const caption = el.closest('figure')?.querySelector('figcaption') ?? null;
	return own.trim() || svg?.getAttribute('aria-label')?.trim() || text(title) || text(caption);
}

/**
 * The picture at `target` that a tap opens: an image, or an SVG (a cover, a figure), that is not
 * part of a link and is not decoration. `null` for everything else.
 */
export function pictureAt(target: Element | null): Picture | null {
	if (!target || target.closest('a[href], a[*|href]')) return null;
	const svg = local(target) === 'svg' ? target : target.closest('svg');
	const element = svg ?? (local(target) === 'img' ? target : null);
	if (!element) return null;
	const box = element.getBoundingClientRect();
	if (box.width < MIN_PICTURE || box.height < MIN_PICTURE) return null;
	const src = svg ? svgSource(svg) : imageSource(element);
	if (!src) return null;
	return { element, src, alt: altOf(element, svg) };
}

function imageSource(img: Element): string | null {
	const current = (img as HTMLImageElement).currentSrc;
	return current || (img as HTMLImageElement).src || img.getAttribute('src');
}

/** An SVG around one image (a cover) is that image; a drawing is shown as an SVG image itself. */
function svgSource(svg: Element): string | null {
	const images = svg.querySelectorAll('image');
	if (images.length === 1) {
		const href = hrefOf(images[0]);
		// Only what the book brought: its resources are `blob:` or `data:` here.
		if (href && /^(blob|data):/.test(href)) return href;
	}
	if (typeof XMLSerializer === 'undefined') return null;
	// An SVG in an `<img>` runs nothing and loads nothing.
	const markup = new XMLSerializer().serializeToString(svg);
	return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(markup)}`;
}

/**
 * Whether a tap on a picture opens it. A wide picture (a cover that fills the page) still lets its
 * outer quarters turn the page.
 */
export function tapOpensPicture(
	action: PageAction,
	picture: { width: number },
	page: number
): boolean {
	return action === 'toggle-chrome' || page <= 0 || picture.width / page < WIDE;
}
