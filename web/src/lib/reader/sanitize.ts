// Book content is untrusted. The page's CSP already blocks scripts in a book (ADR 0009), and these
// helpers are the second layer: `epub.ts` strips whatever could run or load from the network
// before a chapter is shown. The parts that need a DOM take it as an argument, so the rules
// themselves are tested without one.

/** Elements that run code or embed other documents. */
export const FORBIDDEN_ELEMENTS = [
	'script',
	'iframe',
	'embed',
	'object',
	'applet',
	'base'
] as const;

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

/** Remove everything from a parsed chapter that could run code or load another document. */
export function stripActiveContent(doc: Document): void {
	for (const tag of FORBIDDEN_ELEMENTS) {
		for (const el of Array.from(doc.getElementsByTagName(tag))) el.remove();
	}
	for (const el of Array.from(doc.querySelectorAll('meta[http-equiv]'))) {
		if (el.getAttribute('http-equiv')?.toLowerCase() === 'refresh') el.remove();
	}
	for (const el of Array.from(doc.querySelectorAll('*'))) {
		for (const attr of Array.from(el.attributes)) {
			if (isEventHandlerAttribute(attr.name)) el.removeAttribute(attr.name);
			else if (URL_ATTRIBUTES.includes(attr.name.toLowerCase()) && isScriptUrl(attr.value)) {
				el.removeAttribute(attr.name);
			}
		}
	}
}

/** Parse, clean and serialise a chapter. Returns the input unchanged if it cannot be parsed. */
export function sanitizeMarkup(source: string, type: string): string {
	if (typeof DOMParser === 'undefined') return source;
	const doc = new DOMParser().parseFromString(source, type as DOMParserSupportedType);
	if (doc.querySelector('parsererror')) return source;
	stripActiveContent(doc);
	return new XMLSerializer().serializeToString(doc);
}
