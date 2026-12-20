// Metadata matching, the Inbox and editing works (admin only): see /api/v1/inbox and friends.
import { api, call, type Api } from './client';
import type { components } from './schema';
import type { WorkDetail } from './works';

export type InboxPage = components['schemas']['InboxPage'];
export type InboxEntry = components['schemas']['InboxEntry'];
export type InboxItem = components['schemas']['InboxItem'];
export type CandidateInfo = components['schemas']['CandidateInfo'];
export type CandidateList = components['schemas']['CandidateList'];
export type MatchResponse = components['schemas']['MatchResponse'];
export type MatchState = components['schemas']['MatchState'];
export type WorkEdit = components['schemas']['WorkEdit'];
export type SplitResponse = components['schemas']['SplitResponse'];

/** One page of the Inbox, oldest first. `limit` 0 only asks for the total. */
export function getInbox(limit = 20, offset = 0, client: Api = api): Promise<InboxPage> {
	return call(client.GET('/api/v1/inbox', { params: { query: { limit, offset } } }));
}

/** How many works wait for a person (the badge in the admin menu). */
export async function getInboxCount(client: Api = api): Promise<number> {
	return (await getInbox(0, 0, client)).total;
}

/** Look the work up again at the providers. */
export function matchWork(id: number, client: Api = api): Promise<MatchResponse> {
	return call(client.POST('/api/v1/works/{id}/match', { params: { path: { id } } }));
}

/** Search the providers by hand; empty `q`/`author` use the work's own. */
export function searchCandidates(
	id: number,
	q: string,
	author: string,
	client: Api = api
): Promise<CandidateList> {
	return call(
		client.GET('/api/v1/works/{id}/candidates', {
			params: {
				path: { id },
				query: { q: q.trim() || undefined, author: author.trim() || undefined }
			}
		})
	);
}

/** Apply a candidate; answers with the work as it is now. */
export function applyCandidate(
	id: number,
	provider: string,
	externalId: string,
	client: Api = api
): Promise<WorkDetail> {
	return call(
		client.POST('/api/v1/works/{id}/apply', {
			params: { path: { id } },
			body: { provider, external_id: externalId }
		})
	);
}

export async function markNoMatch(id: number, client: Api = api): Promise<void> {
	await call(client.POST('/api/v1/works/{id}/no-match', { params: { path: { id } } }));
}

/** Edit fields by hand (they become locked); answers with the work as it is now. */
export function editWork(id: number, body: WorkEdit, client: Api = api): Promise<WorkDetail> {
	return call(client.PATCH('/api/v1/works/{id}', { params: { path: { id } }, body }));
}

/** Upload a cover image (the server accepts JPEG, PNG, WebP and GIF up to 8 MiB). */
export function uploadCover(id: number, file: File, client: Api = api): Promise<WorkDetail> {
	return call(
		client.POST('/api/v1/works/{id}/cover', {
			params: { path: { id } },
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

/** Merge the works in `from` into `into`; answers with the merged work. */
export function mergeWorks(into: number, from: number[], client: Api = api): Promise<WorkDetail> {
	return call(client.POST('/api/v1/works/merge', { body: { into, from } }));
}

/** Move an item to a new work that copies the metadata of its current one. */
export function splitItem(itemId: number, client: Api = api): Promise<SplitResponse> {
	return call(client.POST('/api/v1/items/{id}/split', { params: { path: { id: itemId } } }));
}
