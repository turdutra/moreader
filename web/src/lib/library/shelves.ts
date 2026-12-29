// Shelves (ADR 0036): the reader's own normal folders, and saved filters, their smart folders.
// Pure.
import type { CollectionInfo } from '../api/organise';
import type { LibraryFilters } from './filters';

export interface Shelf {
	id: number;
	/** The name shown: a folder inside another is shown with its path. */
	name: string;
	/** A reading list: it keeps an order. */
	ordered: boolean;
}

/** "Fiction / Fantasy" for a folder inside another; its own name at the top of the tree. */
export function pathName(folder: CollectionInfo, all: readonly CollectionInfo[]): string {
	const byId = new Map(all.map((f) => [f.id, f]));
	const names = [folder.name];
	const seen = new Set([folder.id]);
	let parent = folder.parent_id;
	while (parent !== null && parent !== undefined && !seen.has(parent)) {
		const next = byId.get(parent);
		if (!next) break;
		seen.add(parent);
		names.unshift(next.name);
		parent = next.parent_id;
	}
	return names.join(' / ');
}

function mineOf(all: readonly CollectionInfo[], kind: CollectionInfo['kind']): Shelf[] {
	return all
		.filter((f) => f.mine && f.kind === kind)
		.map((f) => ({ id: f.id, name: pathName(f, all), ordered: f.ordered }))
		.sort((a, b) => a.name.localeCompare(b.name));
}

/** My shelves, by name. */
export const shelvesOf = (all: readonly CollectionInfo[]): Shelf[] => mineOf(all, 'folder');

/** My saved filters, by name. */
export const savedFiltersOf = (all: readonly CollectionInfo[]): Shelf[] => mineOf(all, 'smart');

/** The names of what is inside a folder, at any depth. */
export function insideOf(all: readonly CollectionInfo[], id: number): string[] {
	const found = new Set([id]);
	for (let grew = true; grew;) {
		grew = false;
		for (const f of all) {
			if (found.has(f.id) || f.parent_id === null || f.parent_id === undefined) continue;
			if (!found.has(f.parent_id)) continue;
			found.add(f.id);
			grew = true;
		}
	}
	found.delete(id);
	return all.filter((f) => found.has(f.id)).map((f) => pathName(f, all));
}

/** The ids of the shelves a filter of the server names, at any depth. */
function shelfIds(json: unknown): number[] {
	if (Array.isArray(json)) return json.flatMap(shelfIds);
	if (typeof json !== 'object' || json === null) return [];
	return Object.entries(json).flatMap(([key, value]) =>
		key === 'in_collection' ? [value].flat().filter((v) => typeof v === 'number') : shelfIds(value)
	);
}

/**
 * Does a saved filter name a shelf that is gone? It must then not be applied without it: that would
 * show more books than it meant.
 */
export function namesGoneShelf(filter: unknown, all: readonly CollectionInfo[]): boolean {
	const known = new Set(all.map((c) => c.id));
	return shelfIds(filter).some((id) => !known.has(id));
}

/** The name of a shelf or folder of the list, for the line of filters. */
export function shelfName(all: readonly CollectionInfo[], id: number): string | undefined {
	const found = all.find((f) => f.id === id);
	return found && pathName(found, all);
}

/** Without the shelves that are gone: the server refuses a filter that names one. */
export function knownShelves(f: LibraryFilters, all: readonly CollectionInfo[]): LibraryFilters {
	const known = new Set(all.map((c) => c.id));
	const shelves = f.shelves.filter((id) => known.has(id));
	return shelves.length === f.shelves.length ? f : { ...f, shelves };
}

/**
 * The shelf whose own order the books can be shown in: the only one in the filter, when it is a
 * reading list.
 */
export function orderedShelf(f: LibraryFilters, all: readonly CollectionInfo[]): number | null {
	if (f.shelves.length !== 1) return null;
	// The server wants exactly one folder in the filter.
	if (f.custom?.includes('"in_collection"')) return null;
	const shelf = all.find((c) => c.id === f.shelves[0]);
	return shelf?.kind === 'folder' && shelf.ordered ? shelf.id : null;
}
