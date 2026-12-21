// Book content is untrusted. The page's CSP already blocks scripts in a book (ADR 0009), and these
// helpers are the second layer: `epub.ts` strips whatever could run or load from the network
// before a chapter is shown. The parts that need a DOM take it as an argument, so the rules
// themselves are tested without one.

import { t } from '../i18n/index.svelte';

/**
 * Elements that run code, embed other documents or submit data: always removed, whatever their
 * attributes. Lower case; names are compared in lower case (`foreignObject` in SVG, `svg:script`
 * with a prefix, `SCRIPT` in HTML are all caught).
 */
export const FORBIDDEN_ELEMENTS = [
	'script',
	'iframe',
	'frame',
	'frameset',
	'embed',
	'object',
	'applet',
	'base',
	'foreignobject',
	'form'
] as const;

/** `<link rel>` values that make the browser fetch or run another document. */
const FORBIDDEN_LINK_RELS = [
	'import',
	'preload',
	'prefetch',
	'prerender',
	'modulepreload',
	'dns-prefetch',
	'preconnect'
];

/** The few parts of a DOM element the rules need, so they can be tested without a DOM. */
export interface ElementLike {
	localName: string;
	attributes: ArrayLike<{ name: string; value: string }>;
	getAttribute(name: string): string | null;
	removeAttribute(name: string): void;
	remove(): void;
}

/** A parsed document, or anything that lists its elements. */
export interface ElementTree {
	querySelectorAll(selectors: string): ArrayLike<ElementLike>;
}

/** Markup types of a chapter (the only resources that need cleaning). */
export function isMarkupType(type: string | undefined): boolean {
	return (
		type === 'application/xhtml+xml' ||
		type === 'text/html' ||
		type === 'image/svg+xml' ||
		type === 'application/xml'
	);
}

/** `onclick`, `onload`, ...: an event handler attribute. */
export function isEventHandlerAttribute(name: string): boolean {
	return /^on/i.test(name.trim());
}

/** A URL that would run script when followed (`javascript:`), ignoring case and whitespace tricks. */
export function isScriptUrl(value: string | null | undefined): boolean {
	if (!value) return false;
	// Browsers drop tabs/newlines and leading control characters inside the scheme.
	// eslint-disable-next-line no-control-regex
	const compact = value.replace(/[\u0000- ]+/g, '').toLowerCase();
	return compact.startsWith('javascript:') || compact.startsWith('vbscript:');
}

/** The attributes that hold a URL. */
const URL_ATTRIBUTES = ['href', 'src', 'xlink:href', 'action', 'formaction', 'data', 'poster'];

/** Attributes that are never kept: they submit data elsewhere or hold a whole document. */
const FORBIDDEN_ATTRIBUTES = ['formaction', 'srcdoc'];

function attr(el: ElementLike, name: string): string {
	return (el.getAttribute(name) ?? '').trim();
}

/** The target URL of an SVG element: `href` or the older `xlink:href`. */
function hrefOf(el: ElementLike): string | null {
	return el.getAttribute('href') ?? el.getAttribute('xlink:href');
}

/**
 * Must this element go, with everything inside it? The always-forbidden elements, and the ones
 * that are harmless or dangerous depending on an attribute:
 * - `<meta http-equiv="refresh">` navigates away;
 * - `<link rel="import|preload|prefetch|...">` loads another document;
 * - SVG `<use>` pointing anywhere but at an id in the same document (`#a`): an external file or
 *   a `data:` document is a way to pull in other markup;
 * - SVG `<animate>`/`<set>` that change an `href` (to `javascript:`) or an `on*` event handler
 *   after the sanitizer has looked at the markup.
 */
export function isForbiddenElement(el: ElementLike): boolean {
	const name = el.localName.toLowerCase();
	if ((FORBIDDEN_ELEMENTS as readonly string[]).includes(name)) return true;
	switch (name) {
		case 'meta':
			return attr(el, 'http-equiv').toLowerCase() === 'refresh';
		case 'link':
			return attr(el, 'rel')
				.toLowerCase()
				.split(/\s+/)
				.some((rel) => FORBIDDEN_LINK_RELS.includes(rel));
		case 'use': {
			const href = hrefOf(el);
			return href !== null && !href.trim().startsWith('#');
		}
		case 'animate':
		case 'set':
		case 'animatetransform':
		case 'animatemotion': {
			const target = attr(el, 'attributeName').toLowerCase();
			const bare = target.slice(target.lastIndexOf(':') + 1);
			return bare === 'href' || bare.startsWith('on');
		}
		default:
			return false;
	}
}

/** Drop the attributes of `el` that run script or submit data. */
export function stripActiveAttributes(el: ElementLike): void {
	for (const attribute of Array.from(el.attributes)) {
		const name = attribute.name.toLowerCase();
		if (isEventHandlerAttribute(name) || FORBIDDEN_ATTRIBUTES.includes(name)) {
			el.removeAttribute(attribute.name);
		} else if (URL_ATTRIBUTES.includes(name) && isScriptUrl(attribute.value)) {
			el.removeAttribute(attribute.name);
		}
	}
}

/** Remove everything from a parsed chapter that could run code or load another document. */
export function stripActiveContent(doc: ElementTree): void {
	// A static list: removing an element also detaches its children, which is harmless.
	for (const el of Array.from(doc.querySelectorAll('*'))) {
		if (isForbiddenElement(el)) el.remove();
		else stripActiveAttributes(el);
	}
}

/** What a chapter that cannot be cleaned is replaced with, in its own markup type. */
export function placeholderFor(type: string): string {
	const note = t('web.reader.unsafeSection');
	if (type === 'image/svg+xml') {
		return '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>';
	}
	if (type === 'text/html') return `<!DOCTYPE html><html><body><p>${note}</p></body></html>`;
	return `<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Unsafe section</title></head><body><p>${note}</p></body></html>`;
}

/**
 * Parse, clean and serialise a chapter. Fails closed: markup that does not parse (or cannot be
 * parsed here, no DOM) is replaced by [`placeholderFor`], never passed on as it is, because the
 * browser that shows it may be more forgiving than this parser.
 */
export function sanitizeMarkup(source: string, type: string): string {
	if (typeof DOMParser === 'undefined') return placeholderFor(type);
	try {
		const doc = new DOMParser().parseFromString(source, type as DOMParserSupportedType);
		if (doc.querySelector('parsererror')) return placeholderFor(type);
		stripActiveContent(doc);
		return new XMLSerializer().serializeToString(doc);
	} catch {
		return placeholderFor(type);
	}
}
