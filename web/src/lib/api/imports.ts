// Import of a reading history from Goodreads or StoryGraph (ADR 0039). The file goes as it is.
import { api, call, type Api } from './client';
import type { components } from './schema';

type Schemas = components['schemas'];

export type ImportPreview = Schemas['ImportPreview'];
export type ImportResult = Schemas['ImportResult'];
export type ImportCounts = Schemas['ImportCounts'];
export type ImportLine = Schemas['ImportLine'];
export type ImportInfo = Schemas['ImportInfo'];

export interface ImportOptions {
	reviews: boolean;
	shelves: boolean;
	to_read: boolean;
}

/** The server takes at most this much. */
export const MAX_IMPORT_BYTES = 10 * 1024 * 1024;

const csv = (file: Blob, options: ImportOptions) => ({
	params: { query: options },
	// The generated type says "string": the file is sent as it is.
	body: file as unknown as string,
	bodySerializer: (body: string) => body,
	headers: { 'Content-Type': 'text/csv' }
});

export function previewImport(
	file: Blob,
	options: ImportOptions,
	client: Api = api
): Promise<ImportPreview> {
	return call(client.POST('/api/v1/me/imports/preview', csv(file, options)));
}

export function createImport(
	file: Blob,
	options: ImportOptions,
	client: Api = api
): Promise<ImportResult> {
	return call(client.POST('/api/v1/me/imports', csv(file, options)));
}

export function listImports(client: Api = api): Promise<ImportInfo[]> {
	return call(client.GET('/api/v1/me/imports'));
}

export function undoImport(id: number, client: Api = api) {
	return call(client.DELETE('/api/v1/me/imports/{id}', { params: { path: { id } } }));
}
