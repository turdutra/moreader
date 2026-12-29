// Count a shelf or genre this reader filtered by, for the order of the Filter dialog.
import { safeStorage } from '../dictionary/language';
import { session } from '../session.svelte';
import { noteUses, readUses, type UseKind, type Uses } from './uses';

export function remember(kind: UseKind, chosen: readonly (string | number)[]): void {
	const user = session.user?.id;
	if (user !== undefined) noteUses(safeStorage(), user, kind, chosen);
}

export function usesOf(kind: UseKind): Uses {
	const user = session.user?.id;
	return user === undefined ? {} : readUses(safeStorage(), user, kind);
}
