import { describe, expect, it, vi } from 'vitest';
import { createApi } from './client';
import { daysLeft, deleteForever, deleteItems, emptyTrash, listTrash, restoreEntry } from './trash';

function jsonFetch(body: unknown, status = 200) {
	return vi.fn<typeof fetch>(
		async () =>
			new Response(status === 204 ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);
}

const client = (fetchFn: ReturnType<typeof jsonFetch>) =>
	createApi({ fetch: fetchFn, baseUrl: 'http://test' });
const sent = (fetchFn: ReturnType<typeof jsonFetch>) => {
	const request = fetchFn.mock.calls[0][0] as Request;
	return `${request.method} ${new URL(request.url).pathname}`;
};

describe('the trash API', () => {
	it('deletes the items it is given, in one request', async () => {
		const fetchFn = jsonFetch({ entries: [], total_size: 0 });
		await deleteItems([3, 4], client(fetchFn));
		expect(sent(fetchFn)).toBe('POST /api/v1/trash');
		expect(await (fetchFn.mock.calls[0][0] as Request).json()).toEqual({ item_ids: [3, 4] });
	});

	it('lists, restores and deletes for good', async () => {
		const list = jsonFetch({ entries: [], total_size: 0 });
		await listTrash(client(list));
		expect(sent(list)).toBe('GET /api/v1/trash');
		const restore = jsonFetch({ work_id: 1, item_id: 2 });
		expect(await restoreEntry(7, client(restore))).toEqual({ work_id: 1, item_id: 2 });
		expect(sent(restore)).toBe('POST /api/v1/trash/7/restore');
		const one = jsonFetch(null, 204);
		await deleteForever(7, client(one));
		expect(sent(one)).toBe('DELETE /api/v1/trash/7');
		const all = jsonFetch({ deleted: 2, kept: 1 });
		expect(await emptyTrash(client(all))).toEqual({ deleted: 2, kept: 1 });
		expect(sent(all)).toBe('DELETE /api/v1/trash');
	});

	it('counts the days that are left', () => {
		const day = 86_400;
		expect(daysLeft({ expires_at: 30 * day }, 0)).toBe(30);
		expect(daysLeft({ expires_at: 30 * day }, 1)).toBe(30);
		expect(daysLeft({ expires_at: 30 * day }, 29 * day + 1)).toBe(1);
		expect(daysLeft({ expires_at: 30 * day }, 31 * day)).toBe(0);
	});
});
