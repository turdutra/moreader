// Typed API client. Types come from schema.d.ts (generated from openapi.json, never edit it).
import createClient from 'openapi-fetch';
import type { paths } from './schema';

export type Api = ReturnType<typeof createApi>;

/** Build a client. `baseUrl` is empty in the browser (same origin) and in dev (Vite proxy). */
export function createApi(fetchFn: typeof fetch = (...args) => fetch(...args), baseUrl = '') {
	return createClient<paths>({ baseUrl, fetch: fetchFn });
}

export const api: Api = createApi();
