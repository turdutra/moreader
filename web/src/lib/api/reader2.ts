// Reader 2 (ADR 0020): annotations (highlights, bookmarks), dictionaries and translation.
//
// The server side is built in parallel and these routes are not in `openapi.json` yet, so the
// types below are written by hand from the ADR and the calls go through the app's client without
// its path typing. Every use of these routes goes through this module.
//
// An older server is recognised from `/info`, without asking for a route it does not have: only a
// reader-2 server says `features.translate` (true or false).
import { api, call, type Api } from './client';
import type { ServerInfo } from './info';

// --- feature detection ---

// TODO(openapi): switch to generated types after the server merge
type ReaderFeatures = { translate?: boolean };

/** Does the server have annotations and dictionaries? */
export function reader2Supported(info: ServerInfo | null | undefined): boolean {
	return typeof (info?.features as ReaderFeatures | undefined)?.translate === 'boolean';
}

/** Is machine translation set up on the server (`MOREADER_LIBRETRANSLATE_URL`)? */
export function translateEnabled(info: ServerInfo | null | undefined): boolean {
	return (info?.features as ReaderFeatures | undefined)?.translate === true;
}

// --- annotations ---

export const HIGHLIGHT_COLORS = ['yellow', 'green', 'blue', 'pink', 'purple'] as const;
export type HighlightColor = (typeof HIGHLIGHT_COLORS)[number];

// TODO(openapi): switch to generated types after the server merge
export type AnnotationKind = 'highlight' | 'bookmark';

// TODO(openapi): switch to generated types after the server merge
export interface Annotation {
	id: string;
	item_id: number;
	/** `highlight` or `bookmark` (a newer server may know more). */
	kind: string;
	/** A Readium Locator, `{type:"audio",...}` or `{type:"comic",...}`: parse it, do not trust it. */
	locator: unknown;
	color?: string | null;
	note?: string | null;
	/** Unix seconds. */
	created_at: number;
	updated_at: number;
}

// TODO(openapi): switch to generated types after the server merge
export interface NewAnnotation {
	kind: AnnotationKind;
	locator: object;
	color?: HighlightColor;
	note?: string;
}

// TODO(openapi): switch to generated types after the server merge
export interface AnnotationPatch {
	color?: HighlightColor;
	/** `null` removes the note. */
	note?: string | null;
}

// --- dictionaries and translation ---

// TODO(openapi): switch to generated types after the server merge
export interface DictionaryInfo {
	lang: string;
	size?: number;
	entries?: number;
	built_at?: number | string;
}

// TODO(openapi): switch to generated types after the server merge
export interface TranslateRequest {
	text: string;
	source: string;
	target: string;
}

// --- the untyped calls ---

type Result = Promise<{ data?: unknown; error?: unknown; response: Response }>;

/** The part of the openapi-fetch client used here, without the generated path types. */
interface LooseClient {
	GET(path: string, init?: object): Result;
	POST(path: string, init?: object): Result;
	PATCH(path: string, init?: object): Result;
	DELETE(path: string, init?: object): Result;
}

// TODO(openapi): switch to generated types after the server merge (drop this and use `client`)
const loose = (client: Api) => client as unknown as LooseClient;

/** A list answer, either a bare array or `{items: [...]}`. */
function listOf<T>(body: unknown): T[] {
	if (Array.isArray(body)) return body as T[];
	const items = (body as { items?: unknown } | null | undefined)?.items;
	return Array.isArray(items) ? (items as T[]) : [];
}

export async function listAnnotations(
	itemId: number,
	kind?: AnnotationKind,
	client: Api = api
): Promise<Annotation[]> {
	return listOf<Annotation>(
		await call(
			loose(client).GET('/api/v1/items/{id}/annotations', {
				params: { path: { id: itemId }, query: { kind } }
			})
		)
	);
}

export function createAnnotation(
	itemId: number,
	body: NewAnnotation,
	client: Api = api
): Promise<Annotation> {
	return call(
		loose(client).POST('/api/v1/items/{id}/annotations', {
			params: { path: { id: itemId } },
			body
		})
	) as Promise<Annotation>;
}

export function updateAnnotation(
	id: string,
	body: AnnotationPatch,
	client: Api = api
): Promise<Annotation> {
	return call(
		loose(client).PATCH('/api/v1/annotations/{id}', { params: { path: { id } }, body })
	) as Promise<Annotation>;
}

export async function deleteAnnotation(id: string, client: Api = api): Promise<void> {
	await call(loose(client).DELETE('/api/v1/annotations/{id}', { params: { path: { id } } }));
}

/** The Markdown export of my annotations of a book: a plain link (the cookie authorises it). */
export function annotationsExportUrl(workId: number): string {
	return `/api/v1/works/${encodeURIComponent(String(workId))}/annotations/export.md`;
}

export async function listDictionaries(client: Api = api): Promise<DictionaryInfo[]> {
	return listOf<DictionaryInfo>(await call(loose(client).GET('/api/v1/dictionaries')));
}

/** The answer is checked and shaped by `normalizeLookup` (dictionary/entries.ts). */
export function lookupWords(
	lang: string,
	q: string,
	target: string,
	client: Api = api
): Promise<unknown> {
	return call(
		loose(client).GET('/api/v1/dictionaries/{lang}/lookup', {
			params: { path: { lang }, query: { q, target } }
		})
	);
}

export async function translateText(body: TranslateRequest, client: Api = api): Promise<string> {
	// TODO(openapi): switch to generated types after the server merge (the answer's field name)
	const answer = (await call(loose(client).POST('/api/v1/translate', { body }))) as {
		text?: unknown;
		translation?: unknown;
	} | null;
	const text = answer?.translation ?? answer?.text;
	return typeof text === 'string' ? text : '';
}
