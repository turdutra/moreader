// The review drafts of the signed-in user, live and in the browser's storage.
import { SvelteMap } from 'svelte/reactivity';
import { session } from '../session.svelte';
import { loadDrafts, storeDrafts, type ReviewDraft } from './drafts';

function storage(): Storage | null {
	try {
		return typeof localStorage === 'undefined' ? null : localStorage;
	} catch {
		return null;
	}
}

const all = new SvelteMap<string, ReviewDraft | null>();
let owner: number | null = null;

/** The user's drafts, read from storage when the user changes. Not reactive on purpose. */
let loaded: Record<string, ReviewDraft> = {};

function mine(): number | null {
	const id = session.user?.id ?? null;
	if (id !== owner) {
		owner = id;
		loaded = id === null ? {} : loadDrafts(storage(), id);
	}
	return id;
}

export function draftOf(workId: number): ReviewDraft | null {
	const user = mine();
	if (user === null) return null;
	// The map carries the changes of this visit; storage what was there before it.
	const key = `${user}:${workId}`;
	const changed = all.get(key);
	return changed !== undefined ? changed : (loaded[String(workId)] ?? null);
}

export function setDraft(workId: number, draft: ReviewDraft | null): void {
	const user = mine();
	if (user === null) return;
	const before = draftOf(workId);
	if (draft === null && before === null) return;
	if (draft) loaded[String(workId)] = draft;
	else delete loaded[String(workId)];
	storeDrafts(storage(), user, loaded);
	all.set(`${user}:${workId}`, draft);
}
