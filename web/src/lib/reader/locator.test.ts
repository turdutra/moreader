import { describe, expect, it } from 'vitest';
import {
	audioLocator,
	audioPercent,
	clampUnit,
	epubLocator,
	parseLocator,
	pdfLocator,
	pdfPageOf,
	pdfPercent,
	percentOf,
	restoreTarget
} from './locator';

describe('percentOf', () => {
	it('turns a fraction into a percent with two decimals', () => {
		expect(percentOf(0)).toBe(0);
		expect(percentOf(0.4234)).toBe(42.34);
		expect(percentOf(1)).toBe(100);
	});
	it('clamps and survives nonsense', () => {
		expect(percentOf(-3)).toBe(0);
		expect(percentOf(7)).toBe(100);
		expect(percentOf(Number.NaN)).toBe(0);
		expect(clampUnit('x')).toBe(0);
		expect(clampUnit(undefined, 0.5)).toBe(0.5);
	});
});

describe('epub locators', () => {
	it('builds a Readium locator with the CFI under locations', () => {
		const l = epubLocator({
			href: 'OEBPS/ch2.xhtml',
			title: 'Chapter 2',
			progression: 0.25,
			totalProgression: 0.4,
			cfi: 'epubcfi(/6/4!/4/2)'
		});
		expect(l).toEqual({
			href: 'OEBPS/ch2.xhtml',
			type: 'application/xhtml+xml',
			title: 'Chapter 2',
			locations: { totalProgression: 0.4, progression: 0.25, cfi: 'epubcfi(/6/4!/4/2)' }
		});
	});
	it('leaves out what it does not know', () => {
		const l = epubLocator({ href: 'a.xhtml', progression: null, totalProgression: 2 });
		expect(l.locations).toEqual({ totalProgression: 1 });
		expect(l.title).toBeUndefined();
	});
	it('round-trips through JSON', () => {
		const l = epubLocator({ href: 'a.xhtml', progression: 0.5, totalProgression: 0.1, cfi: 'c' });
		expect(parseLocator(JSON.parse(JSON.stringify(l)))).toEqual(l);
	});
});

describe('parseLocator', () => {
	it('rejects what is not a locator', () => {
		for (const bad of [null, 5, 'x', [], {}, { href: 3 }]) expect(parseLocator(bad)).toBeNull();
	});
	it('keeps the known fields and drops bad ones', () => {
		const l = parseLocator({
			href: 'c.xhtml',
			type: 'text/html',
			locations: { progression: 'a', totalProgression: 0.3, position: 12, fragments: ['#x', 4] },
			extra: true
		});
		expect(l).toEqual({
			href: 'c.xhtml',
			type: 'text/html',
			locations: { totalProgression: 0.3, position: 12, fragments: ['#x'] }
		});
	});
	it('accepts a locator written by another client (no CFI)', () => {
		const l = parseLocator({
			href: 'chapter3.xhtml',
			type: 'application/xhtml+xml',
			locations: { progression: 0.6, totalProgression: 0.35, position: 40 }
		});
		expect(restoreTarget(l)).toEqual({ kind: 'href', href: 'chapter3.xhtml', progression: 0.6 });
	});
});

describe('restoreTarget', () => {
	it('prefers the CFI, then chapter + progression, then total progression', () => {
		expect(
			restoreTarget({ href: 'a', locations: { cfi: 'epubcfi(/6/2)', progression: 0.1 } })
		).toEqual({ kind: 'cfi', cfi: 'epubcfi(/6/2)' });
		expect(restoreTarget({ href: 'a', locations: { progression: 0 } })).toEqual({
			kind: 'href',
			href: 'a',
			progression: 0
		});
		expect(restoreTarget({ href: 'a', locations: { totalProgression: 0.5 } })).toEqual({
			kind: 'fraction',
			fraction: 0.5
		});
	});
	it('has nothing to restore from an empty locator', () => {
		expect(restoreTarget(null)).toBeNull();
		expect(restoreTarget({ href: 'a' })).toBeNull();
	});
});

describe('pdf locators', () => {
	it('stores the page as the position', () => {
		const l = pdfLocator(5, 10);
		expect(l.type).toBe('application/pdf');
		expect(l.locations).toEqual({ position: 5, progression: 0.4, totalProgression: 0.5 });
		expect(pdfPageOf(l, 10)).toBe(5);
	});
	it('clamps the page into the book', () => {
		expect(pdfLocator(0, 10).locations?.position).toBe(1);
		expect(pdfLocator(99, 10).locations?.position).toBe(10);
		expect(pdfPageOf({ href: 'pdf', locations: { position: 99 } }, 10)).toBe(10);
		expect(pdfPageOf({ href: 'pdf' }, 10)).toBeNull();
	});
	it('counts the last page as 100 percent', () => {
		expect(pdfPercent(1, 200)).toBe(0.5);
		expect(pdfPercent(200, 200)).toBe(100);
		expect(pdfPercent(1, 0)).toBe(0);
	});
});

describe('audio locators', () => {
	it('has the file, the position and the total', () => {
		expect(audioLocator(7, 125.5, 25.5, 3600)).toEqual({
			file_id: 7,
			position_s: 125.5,
			offset_s: 25.5,
			total_s: 3600
		});
		expect(audioLocator(7, -4, -4, null)).toEqual({ file_id: 7, position_s: 0, offset_s: 0 });
	});
	it('gives the percent listened', () => {
		expect(audioPercent(900, 3600)).toBe(25);
		expect(audioPercent(10, null)).toBe(0);
		expect(audioPercent(10, 0)).toBe(0);
		expect(audioPercent(9999, 3600)).toBe(100);
	});
});
