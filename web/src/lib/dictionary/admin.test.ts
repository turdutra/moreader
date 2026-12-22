// The "Dictionaries" admin section: the calls, the texts, and what it shows (rendered on the
// server side).
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import { createApi } from '../api/client';
import {
	cancelDictionaryJob,
	deleteDictionary,
	getDictionarySetup,
	listInstalledDictionaries,
	startDictionaryJob,
	type DictionaryJob,
	type DictionarySetup,
	type InstalledDictionary
} from '../api/dictionaries';
import DictionariesAdmin from '../components/DictionariesAdmin.svelte';
import {
	downloadFraction,
	installedActions,
	isActive,
	jobText,
	targetNames,
	targetsFor
} from './admin';

type Call = { method: string; path: string; body: unknown; headers: Headers };

function fake(reply: unknown, status = 200) {
	const calls: Call[] = [];
	const client = createApi({
		baseUrl: 'http://test',
		fetch: async (input: RequestInfo | URL) => {
			const request = input as Request;
			const text = await request.text();
			calls.push({
				method: request.method,
				path: new URL(request.url).pathname,
				body: text ? JSON.parse(text) : null,
				headers: request.headers
			});
			return new Response(status === 204 ? null : JSON.stringify(reply), {
				status,
				headers: { 'content-type': 'application/json' }
			});
		}
	});
	return { client, calls };
}

const job = (extra: Partial<DictionaryJob> = {}): DictionaryJob => ({
	lang: 'en',
	targets: ['pt'],
	source: 'download',
	state: 'downloading',
	downloaded_bytes: 12 * 1024 * 1024,
	total_bytes: 48 * 1024 * 1024,
	lines: 0,
	entries: 0,
	error: null,
	started_at: 1_750_000_000,
	finished_at: null,
	...extra
});

const setup = (extra: Partial<DictionarySetup> = {}): DictionarySetup => ({
	languages: [
		{ code: 'en', name: 'English', downloadable: true, server_file_bytes: null },
		{ code: 'pt', name: 'Portuguese', downloadable: true, server_file_bytes: null },
		{ code: 'sv', name: 'sv', downloadable: false, server_file_bytes: 2048 }
	],
	targets: [
		{ code: 'pt', name: 'Portuguese' },
		{ code: 'es', name: 'Spanish' }
	],
	job: null,
	...extra
});

const english: InstalledDictionary = {
	lang: 'en',
	size: 209_715_200,
	entries: 900_000,
	forms: 1,
	phrases: 1,
	translations: 1,
	targets: ['pt'],
	built_at: 1_750_000_000,
	source: 'Wiktionary',
	license: 'CC BY-SA 4.0',
	attribution: 'Wiktionary'
};

const show = (s: DictionarySetup, installed: InstalledDictionary[] = []) =>
	render(DictionariesAdmin, { props: { initial: { setup: s, installed } } }).body;

describe('dictionary admin calls', () => {
	it('uses the admin routes, with the CSRF header on writes', async () => {
		const a = fake(setup());
		await getDictionarySetup(a.client);
		await listInstalledDictionaries(a.client);
		await startDictionaryJob({ lang: 'en', targets: ['pt'], source: 'download' }, a.client);
		await cancelDictionaryJob(a.client);
		const b = fake(null, 204);
		await deleteDictionary('en', b.client);
		const calls = [...a.calls, ...b.calls];
		expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
			'GET /api/v1/dictionary-jobs',
			'GET /api/v1/dictionaries',
			'POST /api/v1/dictionary-jobs',
			'DELETE /api/v1/dictionary-jobs',
			'DELETE /api/v1/dictionaries/en'
		]);
		expect(calls[2].body).toEqual({ lang: 'en', targets: ['pt'], source: 'download' });
		expect(calls[4].headers.get('x-requested-with')).toBe('moreader');
	});

	it('throws the server message', async () => {
		const a = fake({ error: 'job_running', message: 'Wait or cancel it.' }, 409);
		await expect(
			startDictionaryJob({ lang: 'en', targets: [], source: 'download' }, a.client)
		).rejects.toMatchObject({ code: 'job_running', message: 'Wait or cancel it.' });
	});
});

describe('dictionary job texts', () => {
	it('knows when a job is running', () => {
		for (const state of ['downloading', 'building', 'finishing', 'cancelling'] as const) {
			expect(isActive(job({ state }))).toBe(true);
		}
		for (const state of ['done', 'failed', 'cancelled'] as const) {
			expect(isActive(job({ state }))).toBe(false);
		}
		expect(isActive(null)).toBe(false);
	});

	it('shows bytes while downloading, then entries', () => {
		expect(jobText(job(), 'English')).toBe('English: downloading, 12.0 MB of 48.0 MB');
		expect(downloadFraction(job())).toBe(0.25);
		expect(jobText(job({ total_bytes: null }), 'English')).toBe('English: downloading, 12.0 MB');
		expect(downloadFraction(job({ total_bytes: null }))).toBeNull();
		const building = job({ state: 'building', lines: 120_000, entries: 80_000 });
		expect(jobText(building, 'English')).toBe(
			'English: building, 120,000 lines read, 80,000 entries'
		);
		expect(downloadFraction(building)).toBeNull();
		expect(jobText(job({ state: 'failed', error: 'disk full' }), 'English')).toBe(
			'English: failed. disk full'
		);
	});

	it('adds only the languages that were ticked, and only to English', () => {
		expect(targetsFor('en', [])).toEqual([]);
		expect(targetsFor('en', ['es', 'pt'])).toEqual(['es', 'pt']);
		expect(targetsFor('pt', ['es'])).toEqual([]);
		expect(targetNames(setup(), ['pt', 'es', 'xx'])).toBe('Portuguese, Spanish, xx');
	});

	it('offers what can be done with an installed one', () => {
		const ids = (lang: string, busy = false) =>
			installedActions(
				setup().languages.find((l) => l.code === lang),
				busy
			).map((i) => [i.id, !!i.disabled]);
		expect(ids('en')).toEqual([
			['rebuild', false],
			['languages', false],
			['remove', false]
		]);
		expect(ids('sv', true)).toEqual([
			['rebuild-file', true],
			['remove', false]
		]);
	});
});

describe('DictionariesAdmin', () => {
	it('offers to add English, with no language ticked, when nothing is installed', () => {
		const html = show(setup());
		expect(html).toContain('No dictionary installed.');
		expect(html).toContain('Add a dictionary');
		expect(html).toContain('<option value="en"');
		// Only the language of the books is asked; other languages are optional and closed.
		expect(html).toMatch(/<details class="targets[^"]*">/);
		expect(html).toContain('Add languages (optional)');
		expect(html).toContain('Also show each English word in');
		expect(html).toContain('Spanish');
		expect(html.split('Also show each English word in')[1]).toContain('Portuguese');
		expect(html).not.toMatch(/<input type="checkbox"[^>]*checked/);
		expect(html).not.toContain('file already on the server');
		expect(html).not.toContain('<progress');
	});

	it('lists what is installed and leaves it out of the languages to add', () => {
		const html = show(setup(), [english]);
		expect(html).toContain('English');
		expect(html).toContain('Translations: Portuguese');
		expect(html).toContain('200 MB');
		expect(html).toContain('Manage English');
		expect(html).not.toContain('<option value="en"');
		// Translations only exist for English words.
		expect(html).not.toContain('<details');
	});

	it('shows the progress and a way to cancel while a job runs', () => {
		const html = show(setup({ job: job() }));
		expect(html).toContain('English: downloading, 12.0 MB of 48.0 MB');
		expect(html).toContain('<progress');
		expect(html).toContain('value="0.25"');
		expect(html).toContain('Cancel');
		expect(html).toMatch(/type="submit"[^>]*disabled/);
	});

	it('shows why the last job failed', () => {
		const html = show(setup({ job: job({ state: 'failed', error: 'not enough free space' }) }));
		expect(html).toContain('not enough free space');
		expect(html).toContain('role="alert"');
		expect(html).not.toContain('<progress');
	});

	it('offers the file on the server', () => {
		const html = show(
			setup({
				languages: [{ code: 'sv', name: 'sv', downloadable: false, server_file_bytes: 2048 }]
			})
		);
		expect(html).toContain('Build from the file already on the server');
		expect(html).toContain('2.0 KB');
	});
});
