import { describe, expect, it } from 'vitest';
import {
	DEFAULT_SETTINGS,
	MAX_BOOK_SETTINGS,
	bookPart,
	epubCss,
	loadBookSettings,
	saveBookSettings,
	loadSettings,
	marginGap,
	normalizeSettings,
	saveSettings,
	themeColors
} from './settings';

describe('normalizeSettings', () => {
	it('fills in defaults for anything missing or wrong', () => {
		expect(normalizeSettings(null)).toEqual(DEFAULT_SETTINGS);
		expect(normalizeSettings({ flow: 'sideways', theme: 'neon', margin: 'huge' })).toEqual(
			DEFAULT_SETTINGS
		);
		expect(normalizeSettings({ fontPercent: 'big', lineHeight: Number.NaN })).toEqual(
			DEFAULT_SETTINGS
		);
	});
	it('keeps valid choices', () => {
		const s = normalizeSettings({
			flow: 'scrolled',
			fontPercent: 130,
			lineHeight: 1.8,
			margin: 'wide',
			theme: 'sepia',
			font: 'own:3',
			justified: true
		});
		expect(s).toEqual({
			flow: 'scrolled',
			fontPercent: 130,
			lineHeight: 1.8,
			margin: 'wide',
			theme: 'sepia',
			font: 'own:3',
			justified: true
		});
	});
	it('clamps the sizes to their range and step', () => {
		expect(normalizeSettings({ fontPercent: 10 }).fontPercent).toBe(70);
		expect(normalizeSettings({ fontPercent: 999 }).fontPercent).toBe(220);
		expect(normalizeSettings({ fontPercent: 104 }).fontPercent).toBe(100);
		expect(normalizeSettings({ lineHeight: 0.5 }).lineHeight).toBe(1.2);
		expect(normalizeSettings({ lineHeight: 1.34 }).lineHeight).toBe(1.3);
	});
});

describe('storage', () => {
	it('round-trips through a storage object', () => {
		const data = new Map<string, string>();
		const storage = {
			getItem: (k: string) => data.get(k) ?? null,
			setItem: (k: string, v: string) => void data.set(k, v)
		};
		const s = { ...DEFAULT_SETTINGS, theme: 'dark' as const, fontPercent: 120 };
		saveSettings(storage, s);
		expect(loadSettings(storage)).toEqual(s);
	});
	it('survives missing, broken or throwing storage', () => {
		expect(loadSettings(null)).toEqual(DEFAULT_SETTINGS);
		expect(loadSettings({ getItem: () => '{oops' })).toEqual(DEFAULT_SETTINGS);
		expect(
			loadSettings({
				getItem: () => {
					throw new Error('blocked');
				}
			})
		).toEqual(DEFAULT_SETTINGS);
		expect(() =>
			saveSettings(
				{
					setItem: () => {
						throw new Error('full');
					}
				},
				DEFAULT_SETTINGS
			)
		).not.toThrow();
	});
});

describe('themes and css', () => {
	it('auto follows the system', () => {
		expect(themeColors('auto', true).scheme).toBe('dark');
		expect(themeColors('auto', false).scheme).toBe('light');
		expect(themeColors('sepia', true).background).toBe('#f4ecd8');
	});
	it('margins widen the gap', () => {
		expect(marginGap('narrow')).toBeLessThan(marginGap('normal'));
		expect(marginGap('normal')).toBeLessThan(marginGap('wide'));
	});
	it('puts the choices into the style sheet', () => {
		const css = epubCss(
			{ ...DEFAULT_SETTINGS, theme: 'sepia', fontPercent: 140, lineHeight: 1.7 },
			false
		);
		expect(css).toContain('font-size: 140% !important');
		expect(css).toContain('line-height: 1.7 !important');
		expect(css).toContain('background-color: #f4ecd8 !important');
		expect(css).toContain('color-scheme: light');
	});
});

describe('fonts and justification', () => {
	const css = (patch: object, faces: { url: string }[] = []) =>
		epubCss(normalizeSettings(patch), false, faces);

	it('refuses a font that is not one of the choices', () => {
		for (const font of ['own:', 'own:0', 'own:1"', 'comic', 'serif; }']) {
			expect(normalizeSettings({ font }).font).toBe('book');
		}
	});

	it('leaves the book alone by default', () => {
		expect(css({})).not.toContain('font-family');
		expect(css({})).not.toContain('justify');
	});

	it('loads an uploaded font from its address and never changes code', () => {
		const out = css({ font: 'own:2' }, [{ url: 'http://h/api/v1/me/fonts/2/file' }]);
		expect(out).toContain('src: url("http://h/api/v1/me/fonts/2/file")');
		expect(out).toMatch(/:not\(pre, pre \*, code/);
		// Without its file the book keeps its own.
		expect(css({ font: 'own:2' })).not.toContain('font-family');
		expect(css({ font: 'sans' })).toContain('sans-serif');
	});

	it('justifies paragraphs with hyphens, not verse, tables or centred text', () => {
		const out = css({ justified: true });
		expect(out).toContain('text-align: justify');
		expect(out).toContain('hyphens: auto');
		const rule = out.slice(out.indexOf(':is(p, li, dd):not('));
		for (const kept of ['verse', 'poem', 'table *', 'center', 'pre *']) {
			expect(rule).toContain(kept);
		}
		expect(rule).not.toContain('h1');
	});
});

describe('settings of one book', () => {
	function storage() {
		const data = new Map<string, string>();
		return {
			getItem: (k: string) => data.get(k) ?? null,
			setItem: (k: string, v: string) => void data.set(k, v)
		};
	}
	const part = (fontPercent: number) => bookPart(normalizeSettings({ fontPercent }));

	it('are kept per book and dropped', () => {
		const s = storage();
		saveBookSettings(s, 1, part(150));
		expect(loadBookSettings(s, 1)?.fontPercent).toBe(150);
		expect(loadBookSettings(s, 2)).toBeNull();
		expect(loadBookSettings(s, 1)).not.toHaveProperty('theme');
		saveBookSettings(s, 1, null);
		expect(loadBookSettings(s, 1)).toBeNull();
	});

	it('are bounded: the one unused longest goes', () => {
		const s = storage();
		for (let i = 1; i <= MAX_BOOK_SETTINGS; i++) saveBookSettings(s, i, part(120));
		saveBookSettings(s, 1, part(130));
		saveBookSettings(s, 999, part(120));
		expect(loadBookSettings(s, 1)?.fontPercent).toBe(130);
		expect(loadBookSettings(s, 2)).toBeNull();
		expect(loadBookSettings(s, 999)).not.toBeNull();
	});

	it('survive a broken store', () => {
		expect(loadBookSettings({ getItem: () => '{' }, 1)).toBeNull();
		expect(loadBookSettings({ getItem: () => '{"a":1}' }, 1)).toBeNull();
		expect(loadBookSettings(null, 1)).toBeNull();
	});
});
