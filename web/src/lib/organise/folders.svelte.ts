// My folders (and the ones others shared), loaded once and shared by the tree, the "Add to folder"
// dialog and the filter builder. Nothing is requested unless the server supports folders.
import { listCollections, organisationSupported, type CollectionInfo } from '../api/organise';
import { errorMessage } from '../format';
import { session } from '../session.svelte';

export const folders = $state({
	list: [] as CollectionInfo[],
	loaded: false,
	loading: false,
	error: null as string | null
});

/** Does this server have folders, hiding and access limits? (False until `/info` is read.) */
export function organisationOn(): boolean {
	return session.phase === 'ready' && session.user !== null && organisationSupported(session.info);
}

let inflight: Promise<void> | null = null;

/** Load the folder list (again when `force`). Errors are kept in `folders.error`. */
export function loadFolders(force = false): Promise<void> {
	if (!organisationOn()) return Promise.resolve();
	if (folders.loaded && !force) return Promise.resolve();
	if (inflight) return inflight;
	folders.loading = true;
	inflight = listCollections()
		.then((list) => {
			folders.list = list;
			folders.loaded = true;
			folders.error = null;
		})
		.catch((e) => {
			folders.error = errorMessage(e);
		})
		.finally(() => {
			folders.loading = false;
			inflight = null;
		});
	return inflight;
}

/** The list changed (a folder was made, moved, renamed or deleted): load it again. */
export function refreshFolders(): Promise<void> {
	return loadFolders(true);
}

/** Forget everything (signing out). */
export function resetFolders(): void {
	folders.list = [];
	folders.loaded = false;
	folders.error = null;
}
