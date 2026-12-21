// The catalog and its generator (scripts/i18n.mjs): both languages agree, the generated files are
// current, and the text survives the way to Android and to the web.
import { describe, expect, it } from 'vitest';
import {
	LOCALES,
	androidResource,
	argsOf,
	escapeAndroid,
	flatten,
	loadCatalogs,
	lostNumberTypes,
	parse,
	readSources,
	reportStrayResources,
	staleFiles,
	unknownResources
} from '../../../../scripts/i18n.mjs';
import { format } from './format';

const catalogs = loadCatalogs(readSources());

describe('the catalog', () => {
	it('has every key in both languages, with the same placeholders and plurals', () => {
		const [en, pt] = LOCALES.map((l) => flatten(readSources()[l]));
		expect([...pt.keys()].sort()).toEqual([...en.keys()].sort());
		// loadCatalogs throws on a placeholder or plural that differs.
		expect(catalogs.get('en')!.size).toBe(en.size);
		expect(en.size).toBeGreaterThan(900);
	});

	it('refuses catalogs that do not agree', () => {
		const load = (en: object, pt: object) => () => loadCatalogs({ en, 'pt-BR': pt });
		expect(load({ a: 'x' }, {})).toThrow('a: missing in pt-BR');
		expect(load({}, { a: 'x' })).toThrow('a: missing in en');
		expect(load({ a: '{x} of {y}' }, { a: '{x} de {z}' })).toThrow('a: placeholders differ');
		expect(load({ a: '{n, plural, one {#} other {#}}' }, { a: '{n}' })).toThrow('plural differs');
		expect(load({ a: '{n, plural, one {#}}' }, { a: '{n, plural, one {#}}' })).toThrow(
			'needs exactly'
		);
		expect(load({ a: 'x', b: '@a' }, { a: 'y', b: '@c' })).toThrow('alias');
		expect(load({ a: 'x' }, { a: ' ' })).toThrow('empty');
	});

	it('resolves aliases, so a shared phrase is written once', () => {
		const made = loadCatalogs({
			en: { common: { ok: 'OK' }, android: { app: { ok: '@common.ok' } } },
			'pt-BR': { common: { ok: 'Certo' }, android: { app: { ok: '@common.ok' } } }
		});
		expect(made.get('pt-BR')!.get('android.app.ok')).toBe('Certo');
	});

	it('generated files are up to date (run `just i18n`)', () => {
		expect(staleFiles(catalogs)).toEqual([]);
	});

	it('the web formatter fills every message of the web client', () => {
		for (const locale of LOCALES) {
			for (const [key, message] of catalogs.get(locale)!) {
				if (key.startsWith('android.')) continue;
				const names = [...argsOf(parse(message)).keys()];
				const params = Object.fromEntries(names.map((name) => [name, 2]));
				const text = format(message, params);
				expect(text, key).not.toMatch(/\{\w+(\}|, plural)|#(?=\s*(book|livro))/);
			}
		}
	});
});

describe('Android strings', () => {
	const text = (message: string, english = message) => androidResource('s', english, message);

	it('escapes what aapt would otherwise read', () => {
		expect(escapeAndroid(`the server's "disk" & <tags> \\`)).toBe(
			'the server\\\'s \\"disk\\" &amp; &lt;tags&gt; \\\\'
		);
		expect(escapeAndroid('one\ntwo\tthree')).toBe('one\\ntwo\\tthree');
		expect(escapeAndroid('?help')).toBe('\\?help');
		expect(escapeAndroid('@here')).toBe('\\@here');
		expect(escapeAndroid(' ends ')).toBe('" ends "');
	});

	it('doubles % only where the string is formatted', () => {
		expect(text('{percent}%')).toContain('>%1$s%%<');
		expect(text('100%')).toBe('    <string name="s" formatted="false">100%</string>');
	});

	it('numbers the arguments in the order of the English sentence', () => {
		const made = text('{total} no total, {used} usados', '{used} used of {total}');
		expect(made).toContain('>%2$s no total, %1$s usados<');
		expect(text('{minutes:02d} min')).toContain('%1$02d min');
	});

	it('gives Portuguese plurals the "many" form too', () => {
		const message = '{n, plural, one {# livro} other {# livros}}';
		const made = androidResource('s', message, message, 'pt-BR');
		expect(made).toContain('<item quantity="many">%1$d livros</item>');
		expect(androidResource('s', message, message, 'en')).not.toContain('"many"');
	});

	it('formats a number as a number in every language', () => {
		const english = '{done:d} of {total:d} from {name}';
		expect(text(english)).toContain('>%1$d of %2$d from %3$s<');
		// The English message decides, also where a translation says less or repeats a value.
		expect(androidResource('s', english, '{name}: {total} / {done} ({done})', 'pt-BR')).toContain(
			'>%3$s: %2$d / %1$d (%1$d)<'
		);
		const plural = '{n, plural, one {# file, {n} in all} other {# files, {n} in all}}';
		expect(text(plural)).toContain('>%1$d files, %1$d in all<');
		expect(() => loadCatalogs({ en: { a: '{n:d}' }, 'pt-BR': { a: '{n}' } })).toThrow(
			'a: placeholders differ'
		);
	});

	it('refuses to turn a number back into text', () => {
		const xml = (value: string) => `<resources><string name="s">${value}</string></resources>`;
		expect(lostNumberTypes(xml('%1$d of %2$s'), xml('%1$s of %2$s'))).toEqual([
			{ key: 'string s', index: '1', type: 'd' }
		]);
		expect(lostNumberTypes(xml('%1$s'), xml('%1$d'))).toEqual([]);
	});

	it('writes plurals as <plurals>, with the text around them in both forms', () => {
		const made = text('Read {count, plural, one {# book} other {# books}} today.');
		expect(made).toBe(
			[
				'    <plurals name="s">',
				'        <item quantity="one">Read %1$d book today.</item>',
				'        <item quantity="other">Read %1$d books today.</item>',
				'    </plurals>'
			].join('\n')
		);
	});
});

describe('strings written by hand (a merge)', () => {
	const generated = '<resources>\n    <string name="ok">OK</string>\n</resources>';

	it('are named, so that they are moved into the catalog and not overwritten', () => {
		const current = `<resources>
    <string name="ok">OK</string>
    <!-- <string name="commented">no</string> -->
    <string name="brand" translatable="false">moreader</string>
    <string name="storage_used">%1$s used</string>
    <plurals name="ok">
        <item quantity="one">%1$d file</item>
        <item quantity="other">%1$d files</item>
    </plurals>
</resources>`;
		// Also one that needs no translation: the generator would drop it all the same.
		expect(unknownResources(current, generated)).toEqual([
			{ key: 'string brand', text: 'moreader' },
			{ key: 'string storage_used', text: '%1$s used' },
			{ key: 'plurals ok', text: '%1$d file | %1$d files' }
		]);
	});

	it('are not in any other resource file either', () => {
		expect(reportStrayResources()).toEqual([]);
	});
});
