import { describe, expect, it, vi } from 'vitest';
import {
	addCollectionWorks,
	ageRatings,
	canSend,
	createBookmark,
	createCollection,
	createEreader,
	deleteBookmark,
	deleteCollection,
	deleteEreader,
	hideWorks,
	listBookmarks,
	listCollectionWorks,
	listCollections,
	listEreaders,
	listHiddenWorks,
	listLibraryWorks,
	moveCollection,
	organisationOf,
	organisationSupported,
	removeCollectionWork,
	sendFileToEreader,
	sendToEreaderEnabled,
	setCollectionOrder,
	unhideWork,
	updateBookmark,
	updateCollection,
	updateUser,
	userAccessOf,
	validateFilter,
	worksQueryString
} from './organise';
import type { UserDetail } from './admin';
import type { ServerInfo } from './info';
import type { WorkDetail } from './works';

type Call = { method: string; path: string; body: unknown; headers: Headers };

/** A fake `fetch` that records what was asked and answers with `reply`. */
function fake(reply: unknown = {}, status = 200, headers: Record<string, string> = {}) {
	const calls: Call[] = [];
	const fetchFn = vi.fn<typeof fetch>(async (input, init) => {
		calls.push({
			method: init?.method ?? 'GET',
			path: String(input),
			body: init?.body === undefined ? undefined : JSON.parse(String(init.body)),
			headers: new Headers(init?.headers)
		});
		if (status === 204) return new Response(null, { status });
		return new Response(JSON.stringify(reply), {
			status,
			headers: { 'content-type': 'application/json', ...headers }
		});
	});
	return { http: { fetch: fetchFn, onUnauthorized: () => undefined }, calls };
}

describe('requests', () => {
	it('sends the CSRF header and JSON body on writes', async () => {
		const { http, calls } = fake({ hidden: 2 });
		expect(await hideWorks([1, 2], http)).toBe(2);
		expect(calls[0]).toMatchObject({
			method: 'POST',
			path: '/api/v1/me/hidden',
			body: { work_ids: [1, 2] }
		});
		expect(calls[0].headers.get('X-Requested-With')).toBe('moreader');
		expect(calls[0].headers.get('Content-Type')).toBe('application/json');
	});

	it('unhides and lists hidden works', async () => {
		const { http, calls } = fake(null, 204);
		await unhideWork(5, http);
		expect(calls[0]).toMatchObject({ method: 'DELETE', path: '/api/v1/me/hidden/5' });
		const list = fake({ items: [], total: 0, limit: 20, offset: 40 });
		await listHiddenWorks({ limit: 20, offset: 40 }, list.http);
		expect(list.calls[0].path).toBe('/api/v1/me/hidden?limit=20&offset=40');
	});

	it('builds the works query with only what is set', () => {
		expect(worksQueryString({})).toBe('');
		expect(
			worksQueryString({
				q: 'dune',
				kind: 'epub',
				libraryId: 2,
				filter: '{"all":[{"tag":"x"}]}',
				sort: '-title',
				includeHidden: true,
				limit: 48,
				offset: 96
			})
		).toBe(
			'?q=dune&kind=epub&library_id=2&filter=%7B%22all%22%3A%5B%7B%22tag%22%3A%22x%22%7D%5D%7D&sort=-title&include_hidden=true&limit=48&offset=96'
		);
		expect(worksQueryString({ includeHidden: false, sort: undefined })).toBe('');
	});

	it('lists works through that query', async () => {
		const { http, calls } = fake({ items: [], total: 0, limit: 48, offset: 0 });
		await listLibraryWorks({ sort: 'added', includeHidden: true }, http);
		expect(calls[0]).toMatchObject({
			method: 'GET',
			path: '/api/v1/works?sort=added&include_hidden=true'
		});
		expect(calls[0].body).toBeUndefined();
	});
});

describe('folders', () => {
	it('lists, creates, changes and deletes', async () => {
		let r = fake([]);
		await listCollections({}, r.http);
		expect(r.calls[0].path).toBe('/api/v1/collections');
		r = fake([]);
		await listCollections({ parentId: 0, shared: false }, r.http);
		expect(r.calls[0].path).toBe('/api/v1/collections?parent_id=0&shared=false');

		r = fake({ id: 3 }, 201);
		await createCollection(
			{ name: 'Fiction', parent_id: null, kind: 'folder', ordered: true },
			r.http
		);
		expect(r.calls[0]).toMatchObject({
			method: 'POST',
			path: '/api/v1/collections',
			body: { name: 'Fiction', parent_id: null, kind: 'folder', ordered: true }
		});

		r = fake({ id: 3 });
		await updateCollection(3, { description: null, visibility: 'shared' }, r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'PATCH',
			path: '/api/v1/collections/3',
			body: { description: null, visibility: 'shared' }
		});

		r = fake(null, 204);
		await deleteCollection(3, r.http);
		expect(r.calls[0]).toMatchObject({ method: 'DELETE', path: '/api/v1/collections/3' });
	});

	it('moves, with null for the top level', async () => {
		let r = fake({ id: 3 });
		await moveCollection(3, 8, r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'POST',
			path: '/api/v1/collections/3/move',
			body: { parent_id: 8 }
		});
		r = fake({ id: 3 });
		await moveCollection(3, null, r.http);
		expect(r.calls[0].body).toEqual({ parent_id: null });
	});

	it('lists, adds, removes and orders works', async () => {
		let r = fake({ items: [], total: 0, limit: 50, offset: 0 });
		await listCollectionWorks(
			4,
			{ limit: 50, offset: 100, sort: '-added', includeHidden: true },
			r.http
		);
		expect(r.calls[0].path).toBe(
			'/api/v1/collections/4/works?limit=50&offset=100&sort=-added&include_hidden=true'
		);

		r = fake({ added: 2 });
		expect(await addCollectionWorks(4, [1, 2, 3], r.http)).toBe(2);
		expect(r.calls[0]).toMatchObject({
			method: 'POST',
			path: '/api/v1/collections/4/works',
			body: { work_ids: [1, 2, 3] }
		});

		r = fake(null, 204);
		await removeCollectionWork(4, 9, r.http);
		expect(r.calls[0]).toMatchObject({ method: 'DELETE', path: '/api/v1/collections/4/works/9' });

		r = fake(null, 204);
		await setCollectionOrder(4, [3, 1, 2], r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'PUT',
			path: '/api/v1/collections/4/order',
			body: { work_ids: [3, 1, 2] }
		});
	});

	it('validates a filter with the filter as a value, not text', async () => {
		const r = fake({ valid: true, matches: 12 });
		const answer = await validateFilter({ all: [{ kind: 'epub' }] }, r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'POST',
			path: '/api/v1/filters/validate',
			body: { filter: { all: [{ kind: 'epub' }] } }
		});
		expect(answer.matches).toBe(12);
	});

	it('turns an error answer into an ApiError with the server message', async () => {
		const r = fake({ error: 'read_only', message: 'Shared read-only.' }, 403);
		await expect(updateCollection(1, { name: 'x' }, r.http)).rejects.toMatchObject({
			name: 'ApiError',
			status: 403,
			code: 'read_only',
			message: 'Shared read-only.'
		});
	});

	it('calls the unauthorized handler on 401', async () => {
		const onUnauthorized = vi.fn();
		const r = fake({ error: 'unauthorized', message: 'no' }, 401);
		await expect(listCollections({}, { ...r.http, onUnauthorized })).rejects.toMatchObject({
			status: 401
		});
		expect(onUnauthorized).toHaveBeenCalledOnce();
	});

	it('reports a network failure as status 0', async () => {
		const http = { fetch: vi.fn<typeof fetch>(async () => Promise.reject(new TypeError('x'))) };
		await expect(listCollections({}, http)).rejects.toMatchObject({ status: 0, code: 'network' });
	});
});

describe('bookmarks', () => {
	it('lists, creates, updates and deletes', async () => {
		let r = fake([]);
		await listBookmarks(7, r.http);
		expect(r.calls[0].path).toBe('/api/v1/items/7/bookmarks');
		r = fake({ id: 'u' }, 201);
		await createBookmark(7, { page: 12 }, r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'POST',
			path: '/api/v1/items/7/bookmarks',
			body: { page: 12 }
		});
		r = fake({ id: 'u' });
		await updateBookmark('a-b', { note: 'great panel' }, r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'PATCH',
			path: '/api/v1/bookmarks/a-b',
			body: { note: 'great panel' }
		});
		r = fake(null, 204);
		await deleteBookmark('a/b', r.http);
		expect(r.calls[0]).toMatchObject({ method: 'DELETE', path: '/api/v1/bookmarks/a%2Fb' });
	});
});

describe('e-readers', () => {
	it('lists, adds, removes and sends', async () => {
		let r = fake([]);
		await listEreaders(r.http);
		expect(r.calls[0].path).toBe('/api/v1/me/ereaders');
		r = fake({ id: 1 }, 201);
		await createEreader({ name: 'Kindle', email: 'k@kindle.com' }, r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'POST',
			body: { name: 'Kindle', email: 'k@kindle.com' }
		});
		r = fake(null, 204);
		await deleteEreader(4, r.http);
		expect(r.calls[0]).toMatchObject({ method: 'DELETE', path: '/api/v1/me/ereaders/4' });
		r = fake({ sent_to: 'Kindle' });
		expect(await sendFileToEreader(9, 4, r.http)).toBe('Kindle');
		expect(r.calls[0]).toMatchObject({
			method: 'POST',
			path: '/api/v1/files/9/send',
			body: { ereader_id: 4 }
		});
	});

	it('surfaces the rate limit with Retry-After', async () => {
		const r = fake({ error: 'rate_limited', message: 'Too many.' }, 429, { 'Retry-After': '120' });
		await expect(sendFileToEreader(9, 4, r.http)).rejects.toMatchObject({
			status: 429,
			code: 'rate_limited',
			retryAfter: 120
		});
	});

	it('knows which formats can be sent', () => {
		expect(['epub', 'pdf', 'mobi'].every(canSend)).toBe(true);
		expect(['audio', 'comic', 'fb2'].some(canSend)).toBe(false);
	});
});

describe('admin: what a user may see', () => {
	it('patches the access fields', async () => {
		const r = fake({ id: 2 });
		await updateUser(2, { library_access: 'some', library_ids: [1], max_age_rating: null }, r.http);
		expect(r.calls[0]).toMatchObject({
			method: 'PATCH',
			path: '/api/v1/users/2',
			body: { library_access: 'some', library_ids: [1], max_age_rating: null }
		});
	});

	it('reads the access of a user row, or null from an older server', () => {
		const base = { id: 1, username: 'a', role: 'user', created_at: 0 } as UserDetail;
		expect(userAccessOf(base)).toBeNull();
		expect(
			userAccessOf({
				...base,
				library_access: 'some',
				library_ids: [2],
				max_age_rating: 'PG',
				allow_unrated: true
			} as UserDetail)
		).toEqual({
			library_access: 'some',
			library_ids: [2],
			max_age_rating: 'PG',
			allow_unrated: true
		});
		expect(userAccessOf({ ...base, library_access: 'all' } as UserDetail)).toEqual({
			library_access: 'all',
			library_ids: [],
			max_age_rating: null,
			allow_unrated: false
		});
	});
});

describe('what the server can do', () => {
	const old = { name: 'moreader', version: '1', setup_required: false } as ServerInfo;
	const fresh = {
		...old,
		features: { send_to_ereader: true },
		age_ratings: ['Everyone', 'Teen']
	} as unknown as ServerInfo;

	it('only calls the new endpoints on a server that says it has them', () => {
		expect(organisationSupported(old)).toBe(false);
		expect(organisationSupported(null)).toBe(false);
		expect(organisationSupported(fresh)).toBe(true);
	});

	it('shows send to e-reader only when the server can mail', () => {
		expect(sendToEreaderEnabled(old)).toBe(false);
		expect(sendToEreaderEnabled(fresh)).toBe(true);
		expect(
			sendToEreaderEnabled({
				...old,
				features: { send_to_ereader: false }
			} as unknown as ServerInfo)
		).toBe(false);
	});

	it('reads the age ratings defensively', () => {
		expect(ageRatings(old)).toEqual([]);
		expect(ageRatings(fresh)).toEqual(['Everyone', 'Teen']);
		expect(ageRatings({ ...old, age_ratings: 'x' } as unknown as ServerInfo)).toEqual([]);
	});

	it('reads hidden and folders off a work, defensively', () => {
		expect(organisationOf(null)).toEqual({ hidden: false, collections: [] });
		expect(organisationOf({} as WorkDetail)).toEqual({ hidden: false, collections: [] });
		expect(
			organisationOf({
				hidden: true,
				collections: [{ id: 1, name: 'A' }, { id: 'x' }, null]
			} as unknown as WorkDetail)
		).toEqual({ hidden: true, collections: [{ id: 1, name: 'A' }] });
	});
});
