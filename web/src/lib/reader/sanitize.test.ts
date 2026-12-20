import { describe, expect, it } from 'vitest';
import {
	FORBIDDEN_ELEMENTS,
	isEventHandlerAttribute,
	isMarkupType,
	isScriptUrl,
	sanitizeMarkup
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

describe('sanitizeMarkup without a DOM', () => {
	it('returns the input unchanged when there is no DOMParser (tests, workers)', () => {
		expect(sanitizeMarkup('<p>hi</p>', 'application/xhtml+xml')).toBe('<p>hi</p>');
	});
});
