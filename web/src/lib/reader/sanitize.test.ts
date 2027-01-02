import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	FORBIDDEN_ELEMENTS,
	cleanBook,
	isEventHandlerAttribute,
	isForbiddenElement,
	isScriptUrl,
	markupType,
	placeholderFor,
	sanitizeMarkup,
	stripActiveContent,
	type ElementLike
} from './sanitize';

describe('isScriptUrl', () => {
	it('catches javascript: in its disguises', () => {
		expect(isScriptUrl('javascript:alert(1)')).toBe(true);
		expect(isScriptUrl('  JaVaScRiPt:alert(1)')).toBe(true);
		expect(isScriptUrl('java\tscript:alert(1)')).toBe(true);
		expect(isScriptUrl('\u0001javascript:alert(1)')).toBe(true);
		expect(isScriptUrl('vbscript:x')).toBe(true);
	});
	it('lets ordinary links through', () => {
		for (const ok of ['chapter1.xhtml#a', 'https://example.org', 'mailto:a@b.c', '', null]) {
			expect(isScriptUrl(ok)).toBe(false);
		}
	});
});

describe('attribute and type rules', () => {
	it('knows event handlers', () => {
		for (const a of ['onclick', 'onLoad', ' onerror'])
			expect(isEventHandlerAttribute(a)).toBe(true);
		for (const a of ['class', 'href', 'data-on', 'xml:lang'])
			expect(isEventHandlerAttribute(a)).toBe(false);
	});
	it('knows which resources are markup', () => {
		expect(markupType('application/xhtml+xml')).toBe('application/xhtml+xml');
		expect(markupType('Application/XHTML+XML; charset=utf-8')).toBe('application/xhtml+xml');
		expect(markupType('image/svg+xml')).toBe('image/svg+xml');
		expect(markupType('text/xml')).toBe('text/xml');
		expect(markupType('text/css')).toBe(null);
		expect(markupType(undefined)).toBe(null);
	});
	it('forbids code and embedding elements', () => {
		expect(FORBIDDEN_ELEMENTS).toEqual(expect.arrayContaining(['script', 'iframe', 'object']));
	});
});

/** A stand-in for a DOM element: enough for the rules, which never look at the tree. */
class FakeElement implements ElementLike {
	removed = false;
	private attrs: Map<string, string>;
	constructor(
		readonly localName: string,
		attrs: Record<string, string> = {}
	) {
		this.attrs = new Map(Object.entries(attrs));
	}
	get attributes() {
		return Array.from(this.attrs, ([name, value]) => ({ name, value }));
	}
	getAttribute(name: string) {
		return this.attrs.get(name) ?? null;
	}
	removeAttribute(name: string) {
		this.attrs.delete(name);
	}
	remove() {
		this.removed = true;
	}
	has(name: string) {
		return this.attrs.has(name);
	}
}

const el = (name: string, attrs?: Record<string, string>) => new FakeElement(name, attrs);

function clean(...elements: FakeElement[]) {
	stripActiveContent({ querySelectorAll: () => elements });
	return elements.map((e) => e.removed);
}

describe('elements that are removed', () => {
	it('removes code, embedding and form elements, in any case or namespace prefix', () => {
		const names = [
			'script',
			'SCRIPT',
			'iframe',
			'frame',
			'frameset',
			'embed',
			'object',
			'applet',
			'base',
			'foreignObject',
			'form'
		];
		expect(clean(...names.map((n) => el(n)))).toEqual(names.map(() => true));
	});

	it('removes <foreignObject> (HTML inside SVG)', () => {
		expect(isForbiddenElement(el('foreignObject'))).toBe(true);
		expect(FORBIDDEN_ELEMENTS).toContain('foreignobject');
	});

	it('removes <meta http-equiv=refresh> but keeps other meta tags', () => {
		expect(isForbiddenElement(el('meta', { 'http-equiv': 'refresh', content: '0;url=//x' }))).toBe(
			true
		);
		expect(isForbiddenElement(el('meta', { 'http-equiv': ' Refresh ' }))).toBe(true);
		expect(isForbiddenElement(el('meta', { charset: 'utf-8' }))).toBe(false);
		expect(isForbiddenElement(el('meta', { 'http-equiv': 'content-type' }))).toBe(false);
	});

	it('removes <link rel=import|preload|prefetch...> but keeps style sheets', () => {
		for (const rel of ['import', 'preload', 'prefetch', 'Prefetch', 'stylesheet preload']) {
			expect(isForbiddenElement(el('link', { rel, href: 'x' })), rel).toBe(true);
		}
		expect(isForbiddenElement(el('link', { rel: 'stylesheet', href: 'x.css' }))).toBe(false);
		expect(isForbiddenElement(el('link', { href: 'x.css' }))).toBe(false);
	});

	it('removes SVG <use> unless it points at an id in the same document', () => {
		for (const href of ['https://x.example/a.svg#i', 'data:image/svg+xml,<svg/>', 'a.svg#i', '']) {
			expect(isForbiddenElement(el('use', { href })), href).toBe(true);
			expect(isForbiddenElement(el('use', { 'xlink:href': href })), href).toBe(true);
			expect(isForbiddenElement(el('use', { href: '#i', 'k:href': href })), href).toBe(true);
		}
		expect(isForbiddenElement(el('use', { href: '#icon' }))).toBe(false);
		expect(isForbiddenElement(el('use', { 'xlink:href': ' #icon' }))).toBe(false);
	});

	it('removes SVG <animate>/<set> that target an href or an event handler', () => {
		for (const name of ['animate', 'set', 'animateTransform']) {
			for (const attributeName of ['href', 'xlink:href', 'HREF', 'onmouseover', 'onclick']) {
				expect(
					isForbiddenElement(el(name, { attributeName, to: 'javascript:alert(1)' })),
					attributeName
				).toBe(true);
			}
		}
		// Animating ordinary properties is fine.
		expect(isForbiddenElement(el('animate', { attributeName: 'opacity' }))).toBe(false);
		expect(isForbiddenElement(el('set', { attributeName: 'fill' }))).toBe(false);
	});

	it('keeps ordinary elements', () => {
		expect(
			clean(el('p'), el('a', { href: 'ch2.xhtml' }), el('img', { src: 'a.png' }), el('svg'))
		).toEqual([false, false, false, false]);
	});
});

describe('attributes that are removed', () => {
	it('removes formaction on any element, and srcdoc', () => {
		const input = el('input', { formaction: 'https://evil.example/', type: 'submit' });
		const button = el('button', { formaction: 'javascript:alert(1)' });
		const frame = el('div', { srcdoc: '<script>1</script>', class: 'x' });
		clean(input, button, frame);
		expect(input.has('formaction')).toBe(false);
		expect(input.has('type')).toBe(true);
		expect(button.has('formaction')).toBe(false);
		expect(frame.has('srcdoc')).toBe(false);
		expect(frame.has('class')).toBe(true);
	});

	it('removes event handlers and script URLs, keeps normal links', () => {
		const a = el('a', { href: ' JavaScript:alert(1)', onclick: 'x()', title: 't' });
		const svgA = el('a', { 'xlink:href': 'java\nscript:alert(1)' });
		// The prefix of XLink is the book's to choose.
		const other = el('a', { 'k:href': 'javascript:alert(1)' });
		const ok = el('a', { href: 'ch2.xhtml#top' });
		clean(a, svgA, other, ok);
		expect(other.has('k:href')).toBe(false);
		expect([a.has('href'), a.has('onclick'), a.has('title')]).toEqual([false, false, true]);
		expect(svgA.has('xlink:href')).toBe(false);
		expect(ok.has('href')).toBe(true);
	});
});

describe('placeholders', () => {
	it('has one for every markup type, itself free of anything active', () => {
		for (const type of ['application/xhtml+xml', 'text/html', 'image/svg+xml', 'application/xml']) {
			const p = placeholderFor(type);
			expect(p.length).toBeGreaterThan(10);
			expect(p).not.toMatch(/<script|on\w+=|javascript:/i);
		}
		expect(placeholderFor('application/xhtml+xml')).toContain('could not be displayed safely');
	});
});

describe('sanitizeMarkup', () => {
	afterEach(() => vi.unstubAllGlobals());

	const evil = '<html xmlns="http://www.w3.org/1999/xhtml"><script>alert(1)</script><p>x';

	it('gives a placeholder, not the source, when there is no DOMParser (tests, workers)', () => {
		const out = sanitizeMarkup(evil, 'application/xhtml+xml');
		expect(out).toBe(placeholderFor('application/xhtml+xml'));
		expect(out).not.toContain('alert');
	});

	it('gives a placeholder, not the source, when the markup does not parse', () => {
		vi.stubGlobal(
			'DOMParser',
			class {
				parseFromString() {
					return { querySelector: (s: string) => (s === 'parsererror' ? {} : null) };
				}
			}
		);
		for (const type of ['application/xhtml+xml', 'image/svg+xml']) {
			const out = sanitizeMarkup(evil, type);
			expect(out).toBe(placeholderFor(type));
			expect(out).not.toContain('alert');
		}
	});

	it('gives a placeholder when parsing or cleaning throws', () => {
		vi.stubGlobal(
			'DOMParser',
			class {
				parseFromString(): never {
					throw new Error('boom');
				}
			}
		);
		expect(sanitizeMarkup(evil, 'application/xhtml+xml')).toBe(
			placeholderFor('application/xhtml+xml')
		);
	});

	it('cleans and serialises a document that parses', () => {
		const script = el('script');
		const p = el('p', { onclick: 'x()' });
		vi.stubGlobal(
			'DOMParser',
			class {
				parseFromString() {
					return { querySelector: () => null, querySelectorAll: () => [script, p] };
				}
			}
		);
		vi.stubGlobal(
			'XMLSerializer',
			class {
				serializeToString() {
					return '<serialised/>';
				}
			}
		);
		expect(sanitizeMarkup('<p/>', 'application/xhtml+xml')).toBe('<serialised/>');
		expect(script.removed).toBe(true);
		expect(p.has('onclick')).toBe(false);
	});
});

describe('cleanBook', () => {
	beforeEach(() => {
		// Enough of a DOM: what was parsed as, and that the cleaned document is what is written.
		vi.stubGlobal(
			'DOMParser',
			class {
				parseFromString(source: string, type: string) {
					const script = el('script');
					return {
						querySelector: () => null,
						querySelectorAll: () => [script],
						written: () => `${type}:${source}:${script.removed ? 'clean' : 'UNSAFE'}`
					};
				}
			}
		);
		vi.stubGlobal(
			'XMLSerializer',
			class {
				serializeToString(doc: { written: () => string }) {
					return doc.written();
				}
			}
		);
	});
	afterEach(() => vi.unstubAllGlobals());

	const book = () => ({
		sections: [{ id: 'a.xhtml' }, { id: 'b.foo' }, { id: 'c.png' }],
		transformTarget: new EventTarget()
	});

	async function passed(type: string, name: string, data: unknown) {
		const b = book();
		cleanBook(b);
		const detail = { type, name, data };
		b.transformTarget.dispatchEvent(new CustomEvent('data', { detail }));
		return { type: detail.type, data: await detail.data };
	}

	it('cleans a chapter of any markup type, also when foliate hands over the file itself', async () => {
		expect(await passed('application/xhtml+xml', 'a.xhtml', 'x')).toEqual({
			type: 'application/xhtml+xml',
			data: 'application/xhtml+xml:x:clean'
		});
		for (const type of ['text/xml', 'application/xml', 'application/xhtml+xml']) {
			const out = await passed(`${type}; charset=utf-8`, 'a.xhtml', new Blob(['x']));
			expect(out).toEqual({ type, data: `${type}:x:clean` });
		}
	});

	it('treats a page of the book as markup, whatever the book says it is', async () => {
		for (const type of ['', 'foo/bar', 'text/plain']) {
			expect(await passed(type, 'b.foo', new Blob(['x']))).toEqual({
				type: 'text/html',
				data: 'text/html:x:clean'
			});
		}
	});

	it('leaves pictures, fonts and style sheets alone', async () => {
		const blob = new Blob(['x']);
		expect(await passed('image/png', 'c.png', blob)).toEqual({ type: 'image/png', data: blob });
		expect(await passed('application/octet-stream', 'font.ttf', blob)).toEqual({
			type: 'application/octet-stream',
			data: blob
		});
		expect(await passed('text/css', 'a.css', 'p{}')).toEqual({ type: 'text/css', data: 'p{}' });
	});

	it('refuses script files', () => {
		const b = book();
		cleanBook(b);
		const detail = { type: 'text/javascript', isScript: true, allow: true };
		b.transformTarget.dispatchEvent(new CustomEvent('load', { detail }));
		expect(detail.allow).toBe(false);
	});

	it('cleans the chapters of a MOBI, which pass through its serializer only', () => {
		const script = el('script');
		const write = (doc: unknown) => (doc && script.removed ? 'clean' : 'UNSAFE');
		const mobi = { sections: [{ id: 0 }], serializer: { serializeToString: write } };
		cleanBook(mobi);
		const doc = { querySelectorAll: () => [script] };
		expect(mobi.serializer.serializeToString(doc)).toBe('clean');
	});

	it('cleans what the search reads', async () => {
		const script = el('script');
		const fb2 = {
			sections: [{ id: 0, createDocument: () => ({ querySelectorAll: () => [script] }) }]
		};
		cleanBook(fb2);
		await fb2.sections[0].createDocument();
		expect(script.removed).toBe(true);
	});
});
