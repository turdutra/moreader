// Deleting books and the trash they stay in for 30 days (ADR 0030). Admins only.
import { api, call, type Api } from './client';
import type { components } from './schema';

export type TrashEntry = components['schemas']['TrashEntry'];
export type TrashList = components['schemas']['TrashList'];
export type RestoredEntry = components['schemas']['RestoredEntry'];
export type EmptiedTrash = components['schemas']['EmptiedTrash'];

/** Put these items (formats of a book) in the trash: all of them or none. */
export const deleteItems = (itemIds: number[], client: Api = api): Promise<TrashList> =>
	call(client.POST('/api/v1/trash', { body: { item_ids: itemIds } }));

/** What is in the trash, the last deleted first. */
export const listTrash = (client: Api = api): Promise<TrashList> =>
	call(client.GET('/api/v1/trash'));

export const restoreEntry = (id: number, client: Api = api): Promise<RestoredEntry> =>
	call(client.POST('/api/v1/trash/{id}/restore', { params: { path: { id } } }));

/** Delete one entry for good. */
export const deleteForever = async (id: number, client: Api = api): Promise<void> => {
	await call(client.DELETE('/api/v1/trash/{id}', { params: { path: { id } } }));
};

/** Delete everything in the trash for good. */
export const emptyTrash = (client: Api = api): Promise<EmptiedTrash> =>
	call(client.DELETE('/api/v1/trash'));

/** Whole days until the entry is deleted for good (`now` in unix seconds). */
export function daysLeft(entry: Pick<TrashEntry, 'expires_at'>, now: number): number {
	return Math.max(0, Math.ceil((entry.expires_at - now) / 86_400));
}
