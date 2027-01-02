// Fonts of one's own for the reader (ADR 0039 slice 7): `/api/v1/me/fonts`.
import { api, call, type Api } from './client';
import type { components } from './schema';

export type Font = components['schemas']['FontInfo'];

export function listFonts(client: Api = api): Promise<Font[]> {
	return call(client.GET('/api/v1/me/fonts'));
}

export function uploadFont(file: File, client: Api = api): Promise<Font> {
	return call(
		client.POST('/api/v1/me/fonts', {
			// The schema calls the part a string; the serializer sends the file itself.
			body: { file: file as unknown as string },
			bodySerializer: () => {
				const form = new FormData();
				form.append('file', file);
				return form;
			}
		})
	);
}

export async function deleteFont(id: number, client: Api = api): Promise<void> {
	await call(client.DELETE('/api/v1/me/fonts/{id}', { params: { path: { id } } }));
}

export const fontFileUrl = (id: number): string => `/api/v1/me/fonts/${id}/file`;
