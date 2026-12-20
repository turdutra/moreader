import { api, call, type Api } from './client';
import type { components } from './schema';

export type ServerInfo = components['schemas']['ServerInfo'];

/** GET /api/v1/info. Throws an `ApiError` if the server answers with an error. */
export async function getServerInfo(client: Api = api): Promise<ServerInfo> {
	return call(client.GET('/api/v1/info'));
}
