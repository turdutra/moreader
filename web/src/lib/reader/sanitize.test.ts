import { afterEach, describe, expect, it, vi } from 'vitest';
import {
	FORBIDDEN_ELEMENTS,
	isEventHandlerAttribute,
	isForbiddenElement,
	isMarkupType,
	isScriptUrl,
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
		expect(isMarkupType('application/xhtml+xml')).toBe(true);
		expect(isMarkupType('image/svg+xml')).toBe(true);
		expect(isMarkupType('text/css')).toBe(false);
		expect(isMarkupType(undefined)).toBe(false);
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
		const ok = el('a', { href: 'ch2.xhtml#top' });
		clean(a, svgA, ok);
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
