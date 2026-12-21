import { describe, expect, it } from 'vitest';
import { createApi } from './client';
import type { ServerInfo } from './info';
import {
	annotationsExportUrl,
	createAnnotation,
	deleteAnnotation,
	listAnnotations,
	listDictionaries,
	lookupWords,
	reader2Supported,
	translateEnabled,
	translateText,
	updateAnnotation
} from './reader2';

type Call = { method: string; url: string; body: unknown; headers: Headers };

function fake(reply: unknown = {}, status = 200) {
	const calls: Call[] = [];
	const client = createApi({
		baseUrl: 'http://test',
		fetch: (async (request: Request) => {
			const text = await request.text();
			const url = new URL(request.url);
			calls.push({
				method: request.method,
				url: url.pathname + url.search,
				body: text ? JSON.parse(text) : null,
				headers: request.headers
			});
			return new Response(status === 204 ? null : JSON.stringify(reply), {
				status,
				headers: { 'Content-Type': 'application/json' }
			});
		}) as typeof fetch
	});
	return { calls, client };
}

const info = (features: object) => ({ features }) as unknown as ServerInfo;

describe('feature detection from /info', () => {
	it('knows an older server by the missing translate feature', () => {
		expect(reader2Supported(info({ send_to_ereader: true }))).toBe(false);
		expect(reader2Supported(null)).toBe(false);
		expect(reader2Supported(info({ translate: false }))).toBe(true);
		expect(translateEnabled(info({ translate: false }))).toBe(false);
		expect(translateEnabled(info({ translate: true }))).toBe(true);
	});
});

describe('annotation calls', () => {
	it('lists by item and kind, from an array or an items object', async () => {
		const a = fake([{ id: 'x' }]);
		expect(await listAnnotations(7, 'bookmark', a.client)).toEqual([{ id: 'x' }]);
		expect(a.calls[0]).toMatchObject({
			method: 'GET',
			url: '/api/v1/items/7/annotations?kind=bookmark'
		});
		const b = fake({ items: [{ id: 'y' }] });
		expect(await listAnnotations(7, undefined, b.client)).toEqual([{ id: 'y' }]);
		expect(b.calls[0].url).toBe('/api/v1/items/7/annotations');
	});

	it('creates, changes and deletes with the CSRF header', async () => {
		const made = fake({ id: 'a1' }, 201);
		await createAnnotation(
			3,
			{ kind: 'highlight', locator: { href: 'c.xhtml' }, color: 'blue' },
			made.client
		);
		expect(made.calls[0]).toMatchObject({
			method: 'POST',
			url: '/api/v1/items/3/annotations',
			body: { kind: 'highlight', locator: { href: 'c.xhtml' }, color: 'blue' }
		});
		expect(made.calls[0].headers.get('X-Requested-With')).toBe('moreader');

		const changed = fake({ id: 'a1' });
		await updateAnnotation('a1', { note: null }, changed.client);
		expect(changed.calls[0]).toMatchObject({
			method: 'PATCH',
			url: '/api/v1/annotations/a1',
			body: { note: null }
		});

		const gone = fake(null, 204);
		await deleteAnnotation('a1', gone.client);
		expect(gone.calls[0]).toMatchObject({ method: 'DELETE', url: '/api/v1/annotations/a1' });
	});

	it('turns an error answer into an ApiError', async () => {
		const a = fake({ error: 'too_many', message: 'Too many annotations.' }, 400);
		await expect(listAnnotations(1, undefined, a.client)).rejects.toMatchObject({
			status: 400,
			message: 'Too many annotations.'
		});
	});

	it('builds the export link of a work', () => {
		expect(annotationsExportUrl(12)).toBe('/api/v1/works/12/annotations/export.md');
	});
});

describe('dictionary and translation calls', () => {
	it('asks for the dictionaries and looks a phrase up', async () => {
		const a = fake([{ lang: 'en' }]);
		expect(await listDictionaries(a.client)).toEqual([{ lang: 'en' }]);
		expect(a.calls[0].url).toBe('/api/v1/dictionaries');
		await lookupWords('en', 'kicked the bucket', 'pt', a.client);
		expect(a.calls[1].url).toBe('/api/v1/dictionaries/en/lookup?q=kicked%20the%20bucket&target=pt');
	});

	it('posts exactly the selection to translate', async () => {
		const a = fake({ text: 'bateu as botas' });
		const body = { text: 'kicked the bucket', source: 'en', target: 'pt' };
		expect(await translateText(body, a.client)).toBe('bateu as botas');
		expect(a.calls[0]).toMatchObject({ method: 'POST', url: '/api/v1/translate', body });
		expect(await translateText(body, fake({ translation: 'ok' }).client)).toBe('ok');
		expect(await translateText(body, fake({}).client)).toBe('');
	});
});
