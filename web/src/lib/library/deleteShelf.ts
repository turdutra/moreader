// Deleting a shelf never deletes another one (ADR 0036). Shelves are a flat list, but underneath
// one folder may hold others, and the server deletes a folder with everything in it: what is
// directly inside moves to the top first (with what it holds).
import {
	deleteCollection,
	listCollections,
	moveCollection,
	type CollectionInfo
} from '../api/organise';
import { errorMessage } from '../format';
import { t } from '../i18n/index.svelte';

export interface DeleteOps {
	list: () => Promise<CollectionInfo[]>;
	move: (id: number, parent: null) => Promise<unknown>;
	remove: (id: number) => Promise<unknown>;
}

const SERVER: DeleteOps = {
	list: () => listCollections(),
	move: (id, parent) => moveCollection(id, parent),
	remove: (id) => deleteCollection(id)
};

/**
 * Delete the folder `id` alone. When a move fails, nothing is deleted and the error says so. The
 * list is read again first: another device may have put something inside.
 */
export async function deleteAlone(id: number, ops: DeleteOps = SERVER): Promise<void> {
	try {
		const inside = (await ops.list()).filter((f) => f.mine && f.parent_id === id);
		for (const folder of inside) await ops.move(folder.id, null);
	} catch (e) {
		throw new Error(t('common.shelfNotDeleted', { error: errorMessage(e) }), { cause: e });
	}
	await ops.remove(id);
}
