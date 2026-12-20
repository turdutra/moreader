import { describe, expect, it } from 'vitest';
import {
	DEFAULT_SETTINGS,
	epubCss,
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
			theme: 'sepia'
		});
		expect(s).toEqual({
			flow: 'scrolled',
			fontPercent: 130,
			lineHeight: 1.8,
			margin: 'wide',
			theme: 'sepia'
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
