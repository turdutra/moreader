// Personal organisation and access control (ADR 0014): hiding, folders, smart folders, the filter
// language, comic bookmarks, e-reader addresses and sending, and what an admin sets per user.
//
// The types come from the generated schema (`schema.d.ts`) and every call goes through the typed
// client, like the rest of this folder. The works list with its `filter`, `sort` and
// `include_hidden` parameters is `listWorks` in `works.ts`.
import { api, call, type Api } from './client';
import type { components } from './schema';
import type { ServerInfo } from './info';
import type { WorkDetail, WorkPage, WorkSummary } from './works';
import type { UserDetail } from './admin';

type Schemas = components['schemas'];

// --- what the server can do ---

/** Always true for a server that sent its `/info` (the web client is built with the server). */
export function organisationSupported(info: ServerInfo | null | undefined): boolean {
	return !!info && typeof info.features === 'object' && info.features !== null;
}

/** `features.send_to_ereader`: the server has SMTP set up. */
export function sendToEreaderEnabled(info: ServerInfo | null | undefined): boolean {
	return info?.features?.send_to_ereader === true;
}

/**
 * The age ratings an admin can limit a user to, most permissive first: the canonical names from
 * the server (`age_ratings` of `GET /api/v1/info`). Ratings with the same rank are equivalent
 * (`Everyone` and `G`); the UI offers exactly what the server lists.
 */
export function ageRatings(info: ServerInfo | null | undefined): string[] {
	return info?.age_ratings ?? [];
}

// --- works: the fields ADR 0014 adds ---

/** A work in a list; `hidden` says I hid it. */
export type OrganisedWork = WorkSummary;
export type OrganisedWorkPage = WorkPage;
export type FolderRef = Schemas['CollectionRef'];

/** What `WorkDetail` says about me and this work: hidden, and the folders of mine it is in. */
export function organisationOf(work: WorkDetail | null | undefined): {
	hidden: boolean;
	collections: FolderRef[];
} {
	return { hidden: work?.hidden ?? false, collections: work?.collections ?? [] };
}

/** `?sort=` of the works list and of folders: `-` in front reverses. */
export type SortKey = 'title' | 'added' | 'series' | 'rating' | 'last_read';
export const SORT_KEYS: readonly SortKey[] = ['title', 'added', 'series', 'rating', 'last_read'];

// --- hiding ---

/**
 * Hide works from my library (never touches the files), at most 500. Resolves with those that
 * were not hidden before.
 */
export async function hideWorks(workIds: number[], client: Api = api): Promise<number[]> {
	const done = await call(client.POST('/api/v1/me/hidden', { body: { work_ids: workIds } }));
	return done?.work_ids ?? [];
}

/** Show works again, at most 500; those that are not hidden are ignored. Resolves with how many. */
export async function unhideWorks(workIds: number[], client: Api = api): Promise<number> {
	const done = await call(client.POST('/api/v1/me/hidden/remove', { body: { work_ids: workIds } }));
	return done?.shown ?? 0;
}

export async function unhideWork(workId: number, client: Api = api): Promise<void> {
	await call(
		client.DELETE('/api/v1/me/hidden/{work_id}', { params: { path: { work_id: workId } } })
	);
}

/** The works I hid. */
export function listHiddenWorks(
	query: { limit?: number; offset?: number } = {},
	client: Api = api
): Promise<OrganisedWorkPage> {
	return call(
		client.GET('/api/v1/me/hidden', {
			params: { query: { limit: query.limit, offset: query.offset } }
		})
	);
}

// --- folders ---

export type FolderKind = Schemas['CollectionKind'];
export type Visibility = Schemas['Visibility'];

/** A folder (`collections` in the database): mine, or one another user shared with me. */
export type CollectionInfo = Schemas['CollectionInfo'];
export type CreateCollection = Schemas['CreateCollectionRequest'];
export type UpdateCollection = Schemas['UpdateCollectionRequest'];

/** A filter is a JSON object; the schema types it loosely, the shape is `filter.ts`'s business. */
type FilterBody = Record<string, never>;
const asFilter = (filter: unknown): FilterBody => filter as FilterBody;

/** A folder or smart folder to create; `filter` is the JSON object of `filter.ts`. */
export type NewCollection = Omit<CreateCollection, 'filter'> & { filter?: unknown };
/** Changes to a folder; `filter` is the JSON object of `filter.ts`. */
export type CollectionChanges = Omit<UpdateCollection, 'filter'> & { filter?: unknown };

/** My folders, then the ones others shared (a flat list: build the tree with `tree.ts`). */
export function listCollections(
	query: { parentId?: number; shared?: boolean } = {},
	client: Api = api
): Promise<CollectionInfo[]> {
	return call(
		client.GET('/api/v1/collections', {
			params: { query: { parent_id: query.parentId, shared: query.shared } }
		})
	);
}

/**
 * Every folder with how many books it has and how many match the chips (`filter` is JSON text, as
 * on the works list): `work_count`, `matching_count` and `finished_count`, smart folders included.
 * The works I hid count too, as they show when the folder is opened.
 */
export function listCollectionCounts(
	query: { filter?: string; libraryId?: number; signal?: AbortSignal } = {},
	client: Api = api
): Promise<CollectionInfo[]> {
	return call(
		client.GET('/api/v1/collections', {
			params: {
				query: {
					counts: true,
					filter: query.filter,
					library_id: query.libraryId,
					include_hidden: true
				}
			},
			signal: query.signal
		})
	);
}

export function createCollection(body: NewCollection, client: Api = api): Promise<CollectionInfo> {
	const { filter, ...rest } = body;
	return call(
		client.POST('/api/v1/collections', {
			body: filter === undefined ? rest : { ...rest, filter: asFilter(filter) }
		})
	);
}

export function getCollection(id: number, client: Api = api): Promise<CollectionInfo> {
	return call(client.GET('/api/v1/collections/{id}', { params: { path: { id } } }));
}

export function updateCollection(
	id: number,
	body: CollectionChanges,
	client: Api = api
): Promise<CollectionInfo> {
	const { filter, ...rest } = body;
	return call(
		client.PATCH('/api/v1/collections/{id}', {
			params: { path: { id } },
			body: filter === undefined ? rest : { ...rest, filter: asFilter(filter) }
		})
	);
}

export async function deleteCollection(id: number, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/collections/{id}', { params: { path: { id } } }));
}

/** Move a folder (with everything in it) under another one of mine, or to the top (`null`). */
export function moveCollection(
	id: number,
	parentId: number | null,
	client: Api = api
): Promise<CollectionInfo> {
	return call(
		client.POST('/api/v1/collections/{id}/move', {
			params: { path: { id } },
			body: { parent_id: parentId }
		})
	);
}

export interface CollectionWorksQuery {
	limit?: number;
	offset?: number;
	sort?: string;
	/** Smart folders only. */
	includeHidden?: boolean;
}

export function listCollectionWorks(
	id: number,
	query: CollectionWorksQuery = {},
	client: Api = api
): Promise<OrganisedWorkPage> {
	return call(
		client.GET('/api/v1/collections/{id}/works', {
			params: {
				path: { id },
				query: {
					limit: query.limit,
					offset: query.offset,
					sort: query.sort,
					include_hidden: query.includeHidden ? true : undefined
				}
			}
		})
	);
}

/** Put works in a (normal) folder, at the end. Resolves with how many were new. */
export async function addCollectionWorks(
	id: number,
	workIds: number[],
	client: Api = api
): Promise<number> {
	const done = await call(
		client.POST('/api/v1/collections/{id}/works', {
			params: { path: { id } },
			body: { work_ids: workIds }
		})
	);
	return done?.added ?? 0;
}

export async function removeCollectionWork(
	id: number,
	workId: number,
	client: Api = api
): Promise<void> {
	await call(
		client.DELETE('/api/v1/collections/{id}/works/{work_id}', {
			params: { path: { id, work_id: workId } }
		})
	);
}

/** Set the order of a reading list: the listed works come first, in this order. */
export async function setCollectionOrder(
	id: number,
	workIds: number[],
	client: Api = api
): Promise<void> {
	await call(
		client.PUT('/api/v1/collections/{id}/order', {
			params: { path: { id } },
			body: { work_ids: workIds }
		})
	);
}

// --- the filter language ---

export type FilterValidation = Schemas['ValidateFilterResponse'];

/** Check a filter without saving it, and count what it matches. A bad filter is `valid: false`. */
export function validateFilter(filter: unknown, client: Api = api): Promise<FilterValidation> {
	return call(client.POST('/api/v1/filters/validate', { body: { filter: asFilter(filter) } }));
}

// --- comic bookmarks ---

export type Bookmark = Schemas['BookmarkInfo'];

export function listBookmarks(itemId: number, client: Api = api): Promise<Bookmark[]> {
	return call(client.GET('/api/v1/items/{id}/bookmarks', { params: { path: { id: itemId } } }));
}

/** Bookmark a page (1-based). The server answers 200 with the old one if the page has one. */
export function createBookmark(
	itemId: number,
	body: { page: number; note?: string | null },
	client: Api = api
): Promise<Bookmark> {
	return call(
		client.POST('/api/v1/items/{id}/bookmarks', { params: { path: { id: itemId } }, body })
	);
}

export function updateBookmark(
	id: string,
	body: { note?: string | null; color?: string | null },
	client: Api = api
): Promise<Bookmark> {
	return call(client.PATCH('/api/v1/bookmarks/{id}', { params: { path: { id } }, body }));
}

export async function deleteBookmark(id: string, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/bookmarks/{id}', { params: { path: { id } } }));
}

// --- send to e-reader ---

export type Ereader = Schemas['EreaderInfo'];

export function listEreaders(client: Api = api): Promise<Ereader[]> {
	return call(client.GET('/api/v1/me/ereaders'));
}

export function createEreader(
	body: { name: string; email: string },
	client: Api = api
): Promise<Ereader> {
	return call(client.POST('/api/v1/me/ereaders', { body }));
}

export async function deleteEreader(id: number, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/me/ereaders/{id}', { params: { path: { id } } }));
}

/** Mail a file to one of my saved e-readers. Resolves with the e-reader's name. */
export async function sendFileToEreader(
	fileId: number,
	ereaderId: number,
	client: Api = api
): Promise<string> {
	const done = await call(
		client.POST('/api/v1/files/{id}/send', {
			params: { path: { id: fileId } },
			body: { ereader_id: ereaderId }
		})
	);
	return done?.sent_to ?? '';
}

/** Formats the server can mail (EPUB, PDF, MOBI/AZW3). */
export function canSend(kind: string): boolean {
	return kind === 'epub' || kind === 'pdf' || kind === 'mobi';
}

// --- admin: what a user may see ---

export type LibraryAccess = Schemas['LibraryAccess'];

/** The access fields of a user row. */
export type UserAccess = Pick<
	UserDetail,
	'library_access' | 'library_ids' | 'max_age_rating' | 'allow_unrated'
> & { max_age_rating: string | null };

export function userAccessOf(user: UserDetail): UserAccess {
	return {
		library_access: user.library_access,
		library_ids: user.library_ids,
		max_age_rating: user.max_age_rating ?? null,
		allow_unrated: user.allow_unrated
	};
}

export type UpdateUser = Schemas['UpdateUserRequest'];

export function updateUser(id: number, body: UpdateUser, client: Api = api): Promise<UserDetail> {
	return call(client.PATCH('/api/v1/users/{id}', { params: { path: { id } }, body }));
}
