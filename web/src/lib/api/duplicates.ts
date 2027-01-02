// Finding duplicates (ADR 0039, 12). Admins only; merging and deleting use their own routes.
import { api, call, type Api } from './client';
import type { components } from './schema';

export type DuplicatePage = components['schemas']['DuplicatePage'];
export type DuplicateGroup = components['schemas']['DuplicateGroup'];
export type DuplicateWork = components['schemas']['DuplicateWork'];
export type DuplicateItem = components['schemas']['DuplicateItem'];

export const listDuplicates = (
	limit: number,
	offset: number,
	client: Api = api
): Promise<DuplicatePage> =>
	call(client.GET('/api/v1/works/duplicates', { params: { query: { limit, offset } } }));

/** These works (or items that are the same file) are not one book. */
export const setDifferent = async (
	body: { work_ids: number[] } | { item_ids: number[] },
	client: Api = api
): Promise<void> => {
	await call(client.POST('/api/v1/works/duplicates/different', { body }));
};
