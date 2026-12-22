import { describe, expect, it, vi } from 'vitest';
import { createApi } from '../api/client';
import { addMany, hideMany, selectAll, sum, unhideMany, worksOf } from './actions';
import { Selection } from './selection.svelte';

type Call = { path: string; body: unknown };

/** A fake server: records what was asked and answers with what `reply` says. */
function fake(reply: (call: Call, n: number) => unknown) {
	const calls: Call[] = [];
	const fetchFn = vi.fn<typeof fetch>(async (input) => {
		const request = input as Request;
		const url = new URL(request.url);
		const text = await request.text();
		const call = { path: url.pathname + url.search, body: text ? JSON.parse(text) : undefined };
		calls.push(call);
		const answer = reply(call, calls.length);
		const failed = answer instanceof Error;
		return new Response(
			JSON.stringify(failed ? { error: 'invalid_request', message: answer.message } : answer),
			{ status: failed ? 400 : 200, headers: { 'content-type': 'application/json' } }
		);
	});
	return { calls, client: createApi({ fetch: fetchFn, baseUrl: 'http://server' }) };
}

const many = Array.from({ length: 1201 }, (_, i) => i + 1);
const workIds = (call: Call) => (call.body as { work_ids: number[] }).work_ids;

describe('selectAll', () => {
	it('takes every match of the search, beyond the loaded page, and keeps the earlier ones', async () => {
		const server = fake(() => ({ total: many.length, ids: many }));
		const selection = new Selection();
		selection.pick(5000, true);
		const done = await selectAll(
			selection,
			'books',
			{ q: 'dune', sort: '-added', includeHidden: true },
			() => true,
			server.client
		);
		expect(done).toBe('ok');
		expect(selection.ids.size).toBe(many.length + 1);
		expect(server.calls[0].path).toBe('/api/v1/works/ids?q=dune&sort=-added&include_hidden=true');
	});

	it('asks for series in the series view, and says when not all fit', async () => {
		const server = fake(() => ({ total: 12_000, ids: [3, 4] }));
		const selection = new Selection();
		expect(await selectAll(selection, 'series', {}, () => true, server.client)).toBe('limit');
		expect(server.calls[0].path).toBe('/api/v1/series/ids');
	});

	it('drops the answer of a search that has changed', async () => {
		const server = fake(() => ({ total: 1, ids: [1] }));
		const selection = new Selection();
		expect(await selectAll(selection, 'books', {}, () => false, server.client)).toBe('stale');
		expect(selection.active).toBe(false);
	});
});

describe('worksOf', () => {
	it('turns series into all their works, 500 series at a time', async () => {
		const server = fake((_, n) => ({ ids: [n * 10, n * 10 + 1] }));
		const series = Array.from({ length: 501 }, (_, i) => i + 1);
		expect(await worksOf('series', series, false, server.client)).toEqual([10, 11, 20, 21]);
		expect(server.calls.map((c) => c.path)).toEqual([
			'/api/v1/series/works',
			'/api/v1/series/works'
		]);
		expect(server.calls[1].body).toEqual({ series_ids: [501], include_hidden: false });
	});

	it('leaves books as they are, without asking', async () => {
		const server = fake(() => ({}));
		expect(await worksOf('books', [2, 1], false, server.client)).toEqual([2, 1]);
		expect(server.calls).toEqual([]);
	});
});

describe('many at once', () => {
	it('hides in chunks, and undo shows exactly what was newly hidden', async () => {
		// Every chunk reports its first id as newly hidden.
		const server = fake((call) =>
			call.path.endsWith('/remove') ? { shown: 3 } : { hidden: 1, work_ids: [workIds(call)[0]] }
		);
		const hidden = await hideMany(many, server.client);
		expect(server.calls.map((c) => workIds(c).length)).toEqual([500, 500, 201]);
		const newly = hidden.results.flat();
		expect(newly).toEqual([1, 501, 1001]);
		const shown = await unhideMany(newly, server.client);
		expect(sum(shown.results)).toBe(3);
		expect(server.calls[3]).toEqual({
			path: '/api/v1/me/hidden/remove',
			body: { work_ids: [1, 501, 1001] }
		});
	});

	it('reports how far it got when a chunk fails', async () => {
		const server = fake((_, n) =>
			n === 2 ? new Error('A folder holds at most 20000 works.') : { added: 500 }
		);
		const added = await addMany(7, many, server.client);
		expect(added.done).toEqual(many.slice(0, 500));
		expect(sum(added.results)).toBe(500);
		expect(String((added.error as Error).message)).toContain('at most 20000');
		expect(server.calls).toHaveLength(2);
		expect(server.calls[0].path).toBe('/api/v1/collections/7/works');
	});
});
