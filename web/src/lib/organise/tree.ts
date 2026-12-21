// Folders as a tree (ADR 0014): build it from the flat list the server sends, check moves, and the
// keyboard behaviour of the tree widget. Pure and tested.

/** Folders nest at most this many levels deep (the server refuses more). */
export const MAX_DEPTH = 8;

/** What the tree needs of a folder (a `CollectionInfo` has all of it). */
export interface FolderLike {
	id: number;
	/** Null or absent at the top (the server sends null, the generated type leaves it out). */
	parent_id?: number | null;
	name: string;
	kind: 'folder' | 'smart';
	position: number;
	mine: boolean;
}

export interface TreeNode<T extends FolderLike = FolderLike> {
	folder: T;
	children: TreeNode<T>[];
	/** 1 for a folder at the top. */
	depth: number;
}

function byPlace(a: FolderLike, b: FolderLike): number {
	return a.position - b.position || a.name.localeCompare(b.name) || a.id - b.id;
}

/**
 * The forest of a flat folder list. A folder whose parent is not in the list (a shared folder,
 * which never has a parent for the viewer) is a root; a loop in bad data cannot hang this: a
 * folder is placed once.
 */
export function buildTree<T extends FolderLike>(list: readonly T[]): TreeNode<T>[] {
	const byId = new Map<number, T>();
	for (const f of list) byId.set(f.id, f);
	const children = new Map<number | null, T[]>();
	for (const f of list) {
		const wanted = f.parent_id ?? null;
		const parent = wanted !== null && wanted !== f.id && byId.has(wanted) ? wanted : null;
		const bucket = children.get(parent) ?? [];
		bucket.push(f);
		children.set(parent, bucket);
	}
	const placed = new Set<number>();
	function build(parent: number | null, depth: number): TreeNode<T>[] {
		const nodes: TreeNode<T>[] = [];
		for (const f of (children.get(parent) ?? []).sort(byPlace)) {
			if (placed.has(f.id)) continue;
			placed.add(f.id);
			nodes.push({ folder: f, depth, children: build(f.id, depth + 1) });
		}
		return nodes;
	}
	// Mine first, then the folders others shared (each group in tree order).
	const roots = build(null, 1);
	return [...roots.filter((n) => n.folder.mine), ...roots.filter((n) => !n.folder.mine)];
}

/** Find a node by folder id. */
export function findNode<T extends FolderLike>(
	roots: readonly TreeNode<T>[],
	id: number
): TreeNode<T> | null {
	for (const node of roots) {
		if (node.folder.id === id) return node;
		const inside = findNode(node.children, id);
		if (inside) return inside;
	}
	return null;
}

/** Ids of everything below a folder (not the folder itself). */
export function descendantIds(roots: readonly TreeNode[], id: number): Set<number> {
	const found = new Set<number>();
	const start = findNode(roots, id);
	const walk = (nodes: readonly TreeNode[]) => {
		for (const n of nodes) {
			found.add(n.folder.id);
			walk(n.children);
		}
	};
	if (start) walk(start.children);
	return found;
}

/** Levels of a subtree: a folder with no children is 1. */
export function height(node: TreeNode): number {
	return 1 + Math.max(0, ...node.children.map(height));
}

/** The folders on the way from the top to a folder, the folder last. */
export function pathTo(roots: readonly TreeNode[], id: number): number[] {
	const walk = (nodes: readonly TreeNode[], trail: number[]): number[] | null => {
		for (const n of nodes) {
			const here = [...trail, n.folder.id];
			if (n.folder.id === id) return here;
			const inside = walk(n.children, here);
			if (inside) return inside;
		}
		return null;
	};
	return walk(roots, []) ?? [];
}

/** `reason` says why when `ok` is false. */
export interface MoveCheck {
	ok: boolean;
	reason: string;
}

const OK: MoveCheck = { ok: true, reason: '' };
const no = (reason: string): MoveCheck => ({ ok: false, reason });

/**
 * May `id` go under `target` (`null`: the top)? Not into itself or something inside it, not into a
 * smart folder or a folder that is not mine, and the result must stay within `MAX_DEPTH` levels.
 */
export function canMove(roots: readonly TreeNode[], id: number, target: number | null): MoveCheck {
	const node = findNode(roots, id);
	if (!node) return no('That folder does not exist.');
	if (!node.folder.mine) return no('This folder is not yours to move.');
	if (target === null) return OK;
	if (target === id) return no('A folder cannot go into itself.');
	if (descendantIds(roots, id).has(target))
		return no('A folder cannot go into one of its own subfolders.');
	const dest = findNode(roots, target);
	if (!dest || !dest.folder.mine) return no('Pick one of your own folders.');
	if (dest.folder.kind === 'smart') return no('A smart folder cannot hold folders.');
	if (dest.depth + height(node) > MAX_DEPTH)
		return no(`Folders go at most ${MAX_DEPTH} levels deep.`);
	return OK;
}

/** Where a new folder may go: my normal folders with room below them, plus the top (`null`). */
export function parentChoices<T extends FolderLike>(
	roots: readonly TreeNode<T>[]
): { id: number; name: string; depth: number }[] {
	const out: { id: number; name: string; depth: number }[] = [];
	const walk = (nodes: readonly TreeNode<T>[]) => {
		for (const n of nodes) {
			if (n.folder.mine && n.folder.kind === 'folder' && n.depth < MAX_DEPTH)
				out.push({ id: n.folder.id, name: n.folder.name, depth: n.depth });
			walk(n.children);
		}
	};
	walk(roots);
	return out;
}

/** Where works may be put: my normal folders, at any depth. */
export function workFolderChoices<T extends FolderLike>(
	roots: readonly TreeNode<T>[]
): { id: number; name: string; depth: number }[] {
	const out: { id: number; name: string; depth: number }[] = [];
	const walk = (nodes: readonly TreeNode<T>[]) => {
		for (const n of nodes) {
			if (n.folder.mine && n.folder.kind === 'folder')
				out.push({ id: n.folder.id, name: n.folder.name, depth: n.depth });
			walk(n.children);
		}
	};
	walk(roots);
	return out;
}

// --- the tree widget ---

export interface Row<T extends FolderLike = FolderLike> {
	node: TreeNode<T>;
	parentId: number | null;
	/** 1-based position among its siblings, and how many there are (aria-posinset / setsize). */
	posInSet: number;
	setSize: number;
}

/** The rows on screen: every node whose ancestors are all expanded, in order. */
export function visibleRows<T extends FolderLike>(
	roots: readonly TreeNode<T>[],
	expanded: ReadonlySet<number>
): Row<T>[] {
	const rows: Row<T>[] = [];
	const walk = (nodes: readonly TreeNode<T>[], parentId: number | null) => {
		nodes.forEach((node, i) => {
			rows.push({ node, parentId, posInSet: i + 1, setSize: nodes.length });
			if (node.children.length > 0 && expanded.has(node.folder.id))
				walk(node.children, node.folder.id);
		});
	};
	walk(roots, null);
	return rows;
}

export interface KeyResult {
	/** Move focus to this folder. */
	focus?: number;
	/** Open or close this folder. */
	toggle?: { id: number; expand: boolean };
	/** Go to this folder. */
	open?: number;
}

/**
 * The WAI-ARIA tree keys: Down/Up move, Right opens a closed folder or goes into the first child,
 * Left closes an open folder or goes to the parent, Home/End jump, Enter and Space open the folder.
 */
export function treeKey(
	rows: readonly Row[],
	expanded: ReadonlySet<number>,
	current: number,
	key: string
): KeyResult | null {
	const i = rows.findIndex((r) => r.node.folder.id === current);
	if (i < 0) return null;
	const row = rows[i];
	const hasChildren = row.node.children.length > 0;
	switch (key) {
		case 'ArrowDown':
			return i + 1 < rows.length ? { focus: rows[i + 1].node.folder.id } : null;
		case 'ArrowUp':
			return i > 0 ? { focus: rows[i - 1].node.folder.id } : null;
		case 'Home':
			return { focus: rows[0].node.folder.id };
		case 'End':
			return { focus: rows[rows.length - 1].node.folder.id };
		case 'ArrowRight':
			if (!hasChildren) return null;
			if (!expanded.has(current)) return { toggle: { id: current, expand: true } };
			return { focus: row.node.children[0].folder.id };
		case 'ArrowLeft':
			if (hasChildren && expanded.has(current)) return { toggle: { id: current, expand: false } };
			return row.parentId !== null ? { focus: row.parentId } : null;
		case 'Enter':
		case ' ':
			return { open: current };
		default:
			return null;
	}
}
