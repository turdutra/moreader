import { api, type Api } from './client';
import type { components } from './schema';

export type ServerInfo = components['schemas']['ServerInfo'];

/** GET /api/v1/info. Throws if the server answers with an error. */
export async function getServerInfo(client: Api = api): Promise<ServerInfo> {
	const { data, error, response } = await client.GET('/api/v1/info');
	if (data === undefined) {
		throw new Error(`GET /api/v1/info failed (${response.status}): ${JSON.stringify(error)}`);
	}
	return data;
}
