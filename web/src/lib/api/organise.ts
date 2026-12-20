// Personal organisation and access control (ADR 0014): hiding, folders, smart folders, the filter
// language, comic bookmarks, e-reader addresses and sending, and what an admin sets per user.
//
// The server side landed in the same release as this file, so none of it is in `openapi.json` /
// `schema.d.ts` yet. The types below are written by hand from the ADR and the server code; every
// one is marked `TODO(openapi)`. Nothing else in the client talks to these endpoints directly:
// when the generated types have them, change this one file.
import { requestJson, type HttpOptions } from './client';
import type { ServerInfo } from './info';
import type { ItemKind, WorkDetail, WorkPage } from './works';
import type { UserDetail } from './admin';
import { buildQuery } from '../url';

export type { HttpOptions };

// --- what the server can do ---

// TODO(openapi): switch to generated types after the server merge
/** The optional parts of `GET /api/v1/info` that ADR 0014 adds. */
interface InfoExtras {
	features?: { send_to_ereader?: boolean };
	age_ratings?: string[];
}

/**
 * Does the server know about folders, hiding and access limits? The ADR adds `features` and
 * `age_ratings` to `GET /api/v1/info`; an older server has neither, and then the client must not
 * call the new endpoints (a 404 would be logged as a console error).
 */
export function organisationSupported(info: ServerInfo | null | undefined): boolean {
	if (!info) return false;
	const extras = info as ServerInfo & InfoExtras;
	return typeof extras.features === 'object' && extras.features !== null;
}

/** `features.send_to_ereader`: the server has SMTP set up. */
export function sendToEreaderEnabled(info: ServerInfo | null | undefined): boolean {
	if (!info) return false;
	return (info as ServerInfo & InfoExtras).features?.send_to_ereader === true;
}

/** The age ratings an admin can limit a user to, most permissive first. */
export function ageRatings(info: ServerInfo | null | undefined): string[] {
	const list = info ? (info as ServerInfo & InfoExtras).age_ratings : undefined;
	return Array.isArray(list) ? list.filter((r): r is string => typeof r === 'string') : [];
}

// --- works: the fields ADR 0014 adds ---

// TODO(openapi): switch to generated types after the server merge
/** A work in a list; `hidden` is new (ADR 0014). */
export type OrganisedWork = WorkPage['items'][number] & { hidden?: boolean };
export interface OrganisedWorkPage {
	items: OrganisedWork[];
	total: number;
	limit: number;
	offset: number;
}

// TODO(openapi): switch to generated types after the server merge
export interface FolderRef {
	id: number;
	name: string;
}

/** What `WorkDetail` says about me and this work: hidden, and the folders of mine it is in. */
export function organisationOf(work: WorkDetail | null | undefined): {
	hidden: boolean;
	collections: FolderRef[];
} {
	const extra = (work ?? {}) as { hidden?: unknown; collections?: unknown };
	const collections = Array.isArray(extra.collections)
		? extra.collections.filter(
				(c): c is FolderRef =>
					typeof c === 'object' &&
					c !== null &&
					typeof (c as FolderRef).id === 'number' &&
					typeof (c as FolderRef).name === 'string'
			)
		: [];
	return { hidden: extra.hidden === true, collections };
}

/** `?sort=` of the works list and of folders: `-` in front reverses. */
export type SortKey = 'title' | 'added' | 'series' | 'rating' | 'last_read';
export const SORT_KEYS: readonly SortKey[] = ['title', 'added', 'series', 'rating', 'last_read'];

export interface LibraryQuery {
	q?: string;
	kind?: ItemKind;
	libraryId?: number;
	/** The filter as JSON text (see `filter.ts`). */
	filter?: string;
	sort?: string;
	includeHidden?: boolean;
	limit?: number;
	offset?: number;
}

/** The query string of `GET /api/v1/works` (only what is set). */
export function worksQueryString(query: LibraryQuery): string {
	return buildQuery({
		q: query.q,
		kind: query.kind,
		library_id: query.libraryId,
		filter: query.filter,
		sort: query.sort,
		include_hidden: query.includeHidden ? 'true' : undefined,
		limit: query.limit,
		offset: query.offset
	});
}

/** `GET /api/v1/works` with the filter, sort and hidden parameters of ADR 0014. */
export function listLibraryWorks(
	query: LibraryQuery,
	http: HttpOptions = {}
): Promise<OrganisedWorkPage> {
	return requestJson('GET', `/api/v1/works${worksQueryString(query)}`, undefined, http);
}

// --- hiding ---

/** Hide works from my library (never touches the files). */
export async function hideWorks(workIds: number[], http: HttpOptions = {}): Promise<number> {
	const done = await requestJson<{ hidden?: number }>(
		'POST',
		'/api/v1/me/hidden',
		{ work_ids: workIds },
		http
	);
	return done?.hidden ?? 0;
}

export async function unhideWork(workId: number, http: HttpOptions = {}): Promise<void> {
	await requestJson('DELETE', `/api/v1/me/hidden/${workId}`, undefined, http);
}

/** The works I hid. */
export function listHiddenWorks(
	query: { limit?: number; offset?: number } = {},
	http: HttpOptions = {}
): Promise<OrganisedWorkPage> {
	return requestJson(
		'GET',
		`/api/v1/me/hidden${buildQuery({ limit: query.limit, offset: query.offset })}`,
		undefined,
		http
	);
}

// --- folders ---

// TODO(openapi): switch to generated types after the server merge
export type FolderKind = 'folder' | 'smart';
export type Visibility = 'private' | 'shared';

// TODO(openapi): switch to generated types after the server merge
/** A folder (`collections` in the database): mine, or one another user shared with me. */
export interface CollectionInfo {
	id: number;
	/** Null at the top, and always null for a folder that is not mine. */
	parent_id: number | null;
	name: string;
	description?: string | null;
	kind: FolderKind;
	/** A reading list: its works keep a given order. */
	ordered: boolean;
	/** A smart folder's filter (JSON). */
	filter?: unknown;
	visibility: Visibility;
	cover_work_id?: number | null;
	cover_url?: string | null;
	position: number;
	/** Null for a smart folder (open it to count). */
	work_count?: number | null;
	owner?: string;
	/** It is mine (I can change it). */
	mine: boolean;
	created_at?: number;
	updated_at?: number;
}

export interface CreateCollection {
	name: string;
	parent_id?: number | null;
	kind?: FolderKind;
	ordered?: boolean;
	filter?: unknown;
	visibility?: Visibility;
	description?: string | null;
}

export interface UpdateCollection {
	name?: string;
	/** `null` clears it. */
	description?: string | null;
	ordered?: boolean;
	filter?: unknown;
	visibility?: Visibility;
	cover_work_id?: number | null;
	position?: number;
}

/** My folders, then the ones others shared (a flat list: build the tree with `tree.ts`). */
export function listCollections(
	query: { parentId?: number; shared?: boolean } = {},
	http: HttpOptions = {}
): Promise<CollectionInfo[]> {
	const qs = buildQuery({
		parent_id: query.parentId,
		shared: query.shared === undefined ? undefined : String(query.shared)
	});
	return requestJson('GET', `/api/v1/collections${qs}`, undefined, http);
}

export function createCollection(
	body: CreateCollection,
	http: HttpOptions = {}
): Promise<CollectionInfo> {
	return requestJson('POST', '/api/v1/collections', body, http);
}

export function getCollection(id: number, http: HttpOptions = {}): Promise<CollectionInfo> {
	return requestJson('GET', `/api/v1/collections/${id}`, undefined, http);
}

export function updateCollection(
	id: number,
	body: UpdateCollection,
	http: HttpOptions = {}
): Promise<CollectionInfo> {
	return requestJson('PATCH', `/api/v1/collections/${id}`, body, http);
}

export async function deleteCollection(id: number, http: HttpOptions = {}): Promise<void> {
	await requestJson('DELETE', `/api/v1/collections/${id}`, undefined, http);
}

/** Move a folder (with everything in it) under another one of mine, or to the top (`null`). */
export function moveCollection(
	id: number,
	parentId: number | null,
	http: HttpOptions = {}
): Promise<CollectionInfo> {
	return requestJson('POST', `/api/v1/collections/${id}/move`, { parent_id: parentId }, http);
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
	http: HttpOptions = {}
): Promise<OrganisedWorkPage> {
	const qs = buildQuery({
		limit: query.limit,
		offset: query.offset,
		sort: query.sort,
		include_hidden: query.includeHidden ? 'true' : undefined
	});
	return requestJson('GET', `/api/v1/collections/${id}/works${qs}`, undefined, http);
}

/** Put works in a (normal) folder, at the end. Resolves with how many were new. */
export async function addCollectionWorks(
	id: number,
	workIds: number[],
	http: HttpOptions = {}
): Promise<number> {
	const done = await requestJson<{ added?: number }>(
		'POST',
		`/api/v1/collections/${id}/works`,
		{ work_ids: workIds },
		http
	);
	return done?.added ?? 0;
}

export async function removeCollectionWork(
	id: number,
	workId: number,
	http: HttpOptions = {}
): Promise<void> {
	await requestJson('DELETE', `/api/v1/collections/${id}/works/${workId}`, undefined, http);
}

/** Set the order of a reading list: the listed works come first, in this order. */
export async function setCollectionOrder(
	id: number,
	workIds: number[],
	http: HttpOptions = {}
): Promise<void> {
	await requestJson('PUT', `/api/v1/collections/${id}/order`, { work_ids: workIds }, http);
}

// --- the filter language ---

// TODO(openapi): switch to generated types after the server merge
export interface FilterValidation {
	valid: boolean;
	/** Where the first problem is, e.g. `all[2].kind`. */
	path?: string | null;
	message?: string | null;
	/** How many works match it now, for me (only when valid). */
	matches?: number | null;
}

/** Check a filter without saving it, and count what it matches. A bad filter is `valid: false`. */
export function validateFilter(filter: unknown, http: HttpOptions = {}): Promise<FilterValidation> {
	return requestJson('POST', '/api/v1/filters/validate', { filter }, http);
}

// --- comic bookmarks ---

// TODO(openapi): switch to generated types after the server merge
export interface Bookmark {
	/** A UUID. */
	id: string;
	item_id: number;
	kind: string;
	locator?: unknown;
	/** The page (1-based) of a comic bookmark. */
	page?: number | null;
	color?: string | null;
	note?: string | null;
	created_at?: number;
	updated_at?: number;
}

export function listBookmarks(itemId: number, http: HttpOptions = {}): Promise<Bookmark[]> {
	return requestJson('GET', `/api/v1/items/${itemId}/bookmarks`, undefined, http);
}

/** Bookmark a page (1-based). The server answers 200 with the old one if the page has one. */
export function createBookmark(
	itemId: number,
	body: { page: number; note?: string | null },
	http: HttpOptions = {}
): Promise<Bookmark> {
	return requestJson('POST', `/api/v1/items/${itemId}/bookmarks`, body, http);
}

export function updateBookmark(
	id: string,
	body: { note?: string | null; color?: string | null },
	http: HttpOptions = {}
): Promise<Bookmark> {
	return requestJson('PATCH', `/api/v1/bookmarks/${encodeURIComponent(id)}`, body, http);
}

export async function deleteBookmark(id: string, http: HttpOptions = {}): Promise<void> {
	await requestJson('DELETE', `/api/v1/bookmarks/${encodeURIComponent(id)}`, undefined, http);
}

// --- send to e-reader ---

// TODO(openapi): switch to generated types after the server merge
export interface Ereader {
	id: number;
	name: string;
	email: string;
	created_at?: number;
}

export function listEreaders(http: HttpOptions = {}): Promise<Ereader[]> {
	return requestJson('GET', '/api/v1/me/ereaders', undefined, http);
}

export function createEreader(
	body: { name: string; email: string },
	http: HttpOptions = {}
): Promise<Ereader> {
	return requestJson('POST', '/api/v1/me/ereaders', body, http);
}

export async function deleteEreader(id: number, http: HttpOptions = {}): Promise<void> {
	await requestJson('DELETE', `/api/v1/me/ereaders/${id}`, undefined, http);
}

/** Mail a file to one of my saved e-readers. Resolves with the e-reader's name. */
export async function sendFileToEreader(
	fileId: number,
	ereaderId: number,
	http: HttpOptions = {}
): Promise<string> {
	const done = await requestJson<{ sent_to?: string }>(
		'POST',
		`/api/v1/files/${fileId}/send`,
		{ ereader_id: ereaderId },
		http
	);
	return done?.sent_to ?? '';
}

/** Formats the server can mail (EPUB, PDF, MOBI/AZW3). */
export function canSend(kind: string): boolean {
	return kind === 'epub' || kind === 'pdf' || kind === 'mobi';
}

// --- admin: what a user may see ---

// TODO(openapi): switch to generated types after the server merge
export type LibraryAccess = 'all' | 'some';

export interface UserAccess {
	library_access: LibraryAccess;
	library_ids: number[];
	/** The highest age rating the user may see; null for no limit. */
	max_age_rating: string | null;
	allow_unrated: boolean;
}

/** The access fields of a user row, or `null` when the server does not send them (older server). */
export function userAccessOf(user: UserDetail): UserAccess | null {
	const u = user as UserDetail & Partial<UserAccess>;
	if (u.library_access !== 'all' && u.library_access !== 'some') return null;
	return {
		library_access: u.library_access,
		library_ids: Array.isArray(u.library_ids) ? u.library_ids : [],
		max_age_rating: typeof u.max_age_rating === 'string' ? u.max_age_rating : null,
		allow_unrated: u.allow_unrated === true
	};
}

export interface UpdateUser {
	role?: 'user' | 'admin';
	library_access?: LibraryAccess;
	library_ids?: number[];
	/** `null` removes the limit. */
	max_age_rating?: string | null;
	allow_unrated?: boolean;
}

export function updateUser(
	id: number,
	body: UpdateUser,
	http: HttpOptions = {}
): Promise<UserDetail & Partial<UserAccess>> {
	return requestJson('PATCH', `/api/v1/users/${id}`, body, http);
}
