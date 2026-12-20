import { describe, expect, it } from 'vitest';
import { themeColors } from './reader/settings';
import {
	THEME_PREFERENCES,
	THEME_STORAGE_KEY,
	applyPreference,
	loadPreference,
	normalizePreference,
	resolveTheme,
	savePreference
} from './theme';

function fakeStorage(initial: Record<string, string> = {}) {
	const data = new Map(Object.entries(initial));
	return {
		data,
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v),
		removeItem: (k: string) => void data.delete(k)
	};
}

function fakeRoot() {
	const attrs = new Map<string, string>();
	return {
		attrs,
		setAttribute: (k: string, v: string) => void attrs.set(k, v),
		removeAttribute: (k: string) => void attrs.delete(k)
	};
}

describe('theme preference', () => {
	it('knows system, light and dark; anything else is system', () => {
		expect(THEME_PREFERENCES).toEqual(['system', 'light', 'dark']);
		expect(normalizePreference('light')).toBe('light');
		expect(normalizePreference('dark')).toBe('dark');
		expect(normalizePreference('system')).toBe('system');
		for (const junk of [null, undefined, '', 'sepia', 'DARK', 3, {}]) {
			expect(normalizePreference(junk)).toBe('system');
		}
	});

	it('loads the saved choice', () => {
		expect(loadPreference(fakeStorage({ [THEME_STORAGE_KEY]: 'dark' }))).toBe('dark');
		expect(loadPreference(fakeStorage())).toBe('system');
		expect(loadPreference(fakeStorage({ [THEME_STORAGE_KEY]: 'neon' }))).toBe('system');
		expect(loadPreference(null)).toBe('system');
	});

	it('follows the system when storage throws', () => {
		const blocked = {
			getItem: () => {
				throw new Error('SecurityError');
			}
		};
		expect(loadPreference(blocked)).toBe('system');
	});

	it('saves light and dark, and forgets system', () => {
		const s = fakeStorage();
		savePreference(s, 'dark');
		expect(s.data.get(THEME_STORAGE_KEY)).toBe('dark');
		savePreference(s, 'light');
		expect(s.data.get(THEME_STORAGE_KEY)).toBe('light');
		savePreference(s, 'system');
		expect(s.data.has(THEME_STORAGE_KEY)).toBe(false);
	});

	it('does not fail when storage throws or is missing', () => {
		const blocked = {
			setItem: () => {
				throw new Error('QuotaExceededError');
			},
			removeItem: () => {
				throw new Error('SecurityError');
			}
		};
		expect(() => savePreference(blocked, 'dark')).not.toThrow();
		expect(() => savePreference(blocked, 'system')).not.toThrow();
		expect(() => savePreference(null, 'dark')).not.toThrow();
	});

	it('resolves system with the system setting, and the choice otherwise', () => {
		expect(resolveTheme('system', true)).toBe('dark');
		expect(resolveTheme('system', false)).toBe('light');
		expect(resolveTheme('light', true)).toBe('light');
		expect(resolveTheme('dark', false)).toBe('dark');
	});

	it('sets data-theme for light and dark and removes it for system', () => {
		const root = fakeRoot();
		applyPreference(root, 'dark');
		expect(root.attrs.get('data-theme')).toBe('dark');
		applyPreference(root, 'light');
		expect(root.attrs.get('data-theme')).toBe('light');
		applyPreference(root, 'system');
		expect(root.attrs.has('data-theme')).toBe(false);
	});
});

// --- the brand tokens: docs/brand/tokens.json is the source, the CSS and the reader must match ---

// Files are read at build time with Vite (no Node types in this project). Paths are relative to the
// web folder (leading slash) or, for the brand docs, to this file.
const text = (files: Record<string, unknown>): string => Object.values(files)[0] as string;
const tokens = JSON.parse(
	text(
		import.meta.glob('../../../docs/brand/tokens.json', {
			query: '?raw',
			import: 'default',
			eager: true
		})
	)
) as {
	themes: Record<'light' | 'dark', Record<string, string>>;
	reader: Record<string, { background: string; text: string; link: string; scheme: string }>;
	pairs: [string, string, number][];
	reader_pairs: [string, string, number][];
};
const css = text(
	import.meta.glob('/src/styles/tokens.css', { query: '?raw', import: 'default', eager: true })
);
const staticFiles = Object.keys(import.meta.glob('/static/**/*'));

function declarations(block: string): Record<string, string> {
	const out: Record<string, string> = {};
	for (const m of block.matchAll(/(--[\w-]+):\s*([^;]+);/g)) out[m[1]] = m[2].trim();
	return out;
}

function blockAfter(start: RegExp): Record<string, string> {
	const m = css.match(start);
	if (!m) throw new Error(`tokens.css has no block matching ${start}`);
	return declarations(m[1]);
}

const light = blockAfter(/^:root \{([^}]*)\}/m);
const darkMedia = blockAfter(
	/@media \(prefers-color-scheme: dark\) \{\s*:root:not\(\[data-theme='light'\]\) \{([^}]*)\}/
);
const darkAttr = blockAfter(/:root\[data-theme='dark'\] \{([^}]*)\}/);

describe('brand tokens in tokens.css', () => {
	for (const name of ['light', 'dark'] as const) {
		const actual = name === 'light' ? light : darkMedia;
		it(`${name} colours equal docs/brand/tokens.json`, () => {
			for (const [key, value] of Object.entries(tokens.themes[name])) {
				expect(actual[`--${key}`]?.toLowerCase(), `--${key} (${name})`).toBe(value.toLowerCase());
			}
		});
	}

	it('the two copies of the dark values are identical', () => {
		expect(darkAttr).toEqual(darkMedia);
		expect(darkMedia['--color-scheme']).toBeUndefined();
	});

	it('the dark block overrides every colour token of the light block', () => {
		const colourKeys = Object.keys(tokens.themes.light).map((k) => `--${k}`);
		for (const key of [...colourKeys, '--shadow-color', '--cover-bg-l']) {
			expect(darkMedia, key).toHaveProperty([key]);
		}
	});

	it('the reader themes equal docs/brand/tokens.json', () => {
		const pairs = { paper: 'light', sepia: 'sepia', night: 'dark' } as const;
		for (const [brandName, readerName] of Object.entries(pairs)) {
			const expected = tokens.reader[brandName];
			const actual = themeColors(readerName, false);
			expect(actual.background.toLowerCase(), brandName).toBe(expected.background.toLowerCase());
			expect(actual.text.toLowerCase(), brandName).toBe(expected.text.toLowerCase());
			expect(actual.link.toLowerCase(), brandName).toBe(expected.link.toLowerCase());
			expect(actual.scheme, brandName).toBe(expected.scheme);
		}
	});
});

// WCAG 2.x relative luminance and contrast ratio (the same maths as docs/brand/contrast.py).
function luminance(hex: string): number {
	const [r, g, b] = [1, 3, 5].map((i) => {
		const s = parseInt(hex.slice(i, i + 2), 16) / 255;
		return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	});
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function ratio(a: string, b: string): number {
	const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

describe('brand contrast (WCAG)', () => {
	it('knows the extremes', () => {
		expect(ratio('#000000', '#ffffff')).toBeCloseTo(21, 5);
		expect(ratio('#ffffff', '#ffffff')).toBeCloseTo(1, 5);
	});

	for (const theme of ['light', 'dark'] as const) {
		it(`every ${theme} token pair reaches its minimum`, () => {
			const colours = tokens.themes[theme];
			for (const [fg, bg, min] of tokens.pairs) {
				expect(ratio(colours[fg], colours[bg]), `${theme}: ${fg} on ${bg}`).toBeGreaterThanOrEqual(
					min
				);
			}
		});
	}

	it('every reader theme reaches its minimum', () => {
		for (const [name, colours] of Object.entries(tokens.reader)) {
			const c = colours as unknown as Record<string, string>;
			for (const [fg, bg, min] of tokens.reader_pairs) {
				expect(ratio(c[fg], c[bg]), `${name}: ${fg} on ${bg}`).toBeGreaterThanOrEqual(min);
			}
		}
	});
});

describe('brand assets', () => {
	it('every font file named in fonts.css exists and is self-hosted', () => {
		const fonts = text(
			import.meta.glob('/src/styles/fonts.css', { query: '?raw', import: 'default', eager: true })
		);
		const urls = [...fonts.matchAll(/url\('([^']+)'\)/g)].map((m) => m[1]);
		expect(urls.length).toBeGreaterThan(0);
		for (const url of urls) {
			expect(url.startsWith('/fonts/'), url).toBe(true);
			expect(staticFiles, url).toContain(`/static${url}`);
		}
		expect(fonts).not.toMatch(/https?:/);
		expect(fonts.match(/font-display: swap/g)?.length).toBe(urls.length);
	});

	it('the font licences ship next to the fonts', () => {
		expect(staticFiles).toContain('/static/fonts/OFL-young-serif.txt');
		expect(staticFiles).toContain('/static/fonts/OFL-atkinson-hyperlegible-next.txt');
	});

	it('the web manifest is linked and its icons exist', () => {
		const html = text(
			import.meta.glob('/src/app.html', { query: '?raw', import: 'default', eager: true })
		);
		expect(html).toContain('rel="manifest" href="%sveltekit.assets%/manifest.webmanifest"');
		const manifest = JSON.parse(
			text(
				import.meta.glob('/static/manifest.webmanifest', {
					query: '?raw',
					import: 'default',
					eager: true
				})
			)
		) as {
			name: string;
			display: string;
			theme_color: string;
			background_color: string;
			icons: { src: string; sizes: string; purpose: string }[];
		};
		expect(manifest.name).toBe('moreader');
		expect(manifest.display).toBe('standalone');
		expect(manifest.theme_color.toLowerCase()).toBe(tokens.themes.light.accent.toLowerCase());
		expect(manifest.background_color.toLowerCase()).toBe(tokens.themes.light.bg.toLowerCase());
		const sizes = manifest.icons.map((i) => `${i.sizes}:${i.purpose}`);
		expect(sizes).toEqual(['192x192:any', '512x512:any', '512x512:maskable']);
		for (const icon of manifest.icons) {
			expect(staticFiles, icon.src).toContain(`/static${icon.src}`);
		}
	});
});

describe('no raw colours in components', () => {
	const components = import.meta.glob('/src/**/*.svelte', {
		query: '?raw',
		import: 'default',
		eager: true
	}) as Record<string, string>;

	// A PDF page is white paper in every theme; nothing else may name a colour (use a token).
	const allowed = new Map([['/src/lib/components/PdfReader.svelte', ['#fff']]]);

	it('finds the components', () => {
		expect(Object.keys(components).length).toBeGreaterThan(20);
	});

	it('components take colours from the tokens, not from hex or rgb() values', () => {
		const offenders: string[] = [];
		for (const [file, source] of Object.entries(components)) {
			if (file.startsWith('/src/vendor/')) continue;
			const found = [...source.matchAll(/#[0-9a-fA-F]{3,8}\b|\brgba?\((?!var\()/g)].map(
				(m) => m[0]
			);
			for (const hit of found) {
				if (!allowed.get(file)?.includes(hit)) offenders.push(`${file}: ${hit}`);
			}
		}
		expect(offenders).toEqual([]);
	});
});
