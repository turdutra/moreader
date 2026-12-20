import { describe, expect, it } from 'vitest';
import {
	MAX_DEPTH,
	buildTree,
	canMove,
	descendantIds,
	findNode,
	parentChoices,
	pathTo,
	treeKey,
	visibleRows,
	workFolderChoices,
	type FolderLike
} from './tree';

let next = 1;
function f(
	name: string,
	parent: number | null = null,
	extra: Partial<FolderLike> = {}
): FolderLike & { name: string } {
	return { id: next++, parent_id: parent, name, kind: 'folder', position: 0, mine: true, ...extra };
}

function sample() {
	next = 1;
	const list = [
		f('Fiction'), // 1
		f('Fantasy', 1), // 2
		f('Sci-fi', 1), // 3
		f('Epic', 2), // 4
		f('Smart', null, { kind: 'smart' }), // 5
		f('Shared by Bob', null, { mine: false }), // 6
		f('Non-fiction', null, { position: 5 }) // 7
	];
	return list;
}

describe('buildTree', () => {
	it('nests by parent and orders by position, then name; mine before shared', () => {
		const roots = buildTree(sample());
		expect(roots.map((n) => n.folder.name)).toEqual([
			'Fiction',
			'Smart',
			'Non-fiction',
			'Shared by Bob'
		]);
		const fiction = roots[0];
		expect(fiction.children.map((n) => n.folder.name)).toEqual(['Fantasy', 'Sci-fi']);
		expect(fiction.children[0].children[0].folder.name).toBe('Epic');
		expect(fiction.children[0].children[0].depth).toBe(3);
	});

	it('makes a folder with an unknown parent a root', () => {
		next = 1;
		const roots = buildTree([f('Orphan', 99)]);
		expect(roots).toHaveLength(1);
	});

	it('places every folder once even when the data has a loop', () => {
		const a = { ...f('A', 2) };
		const b = { ...f('B', 1) };
		a.id = 1;
		b.id = 2;
		const roots = buildTree([a, b]);
		// Neither is a root, so neither is shown; nothing hangs and nothing is shown twice.
		const seen: number[] = [];
		const walk = (nodes: typeof roots) =>
			nodes.forEach((n) => {
				seen.push(n.folder.id);
				walk(n.children);
			});
		walk(roots);
		expect(new Set(seen).size).toBe(seen.length);
	});

	it('finds nodes, paths and descendants', () => {
		const roots = buildTree(sample());
		expect(findNode(roots, 4)?.folder.name).toBe('Epic');
		expect(findNode(roots, 99)).toBeNull();
		expect(pathTo(roots, 4)).toEqual([1, 2, 4]);
		expect([...descendantIds(roots, 1)].sort()).toEqual([2, 3, 4]);
		expect(descendantIds(roots, 4).size).toBe(0);
	});
});

describe('canMove', () => {
	const roots = () => buildTree(sample());

	it('allows moving to the top and into a sibling', () => {
		expect(canMove(roots(), 4, null).ok).toBe(true);
		expect(canMove(roots(), 4, 3).ok).toBe(true);
	});

	it('refuses moving into itself or into its own descendant', () => {
		expect(canMove(roots(), 1, 1)).toMatchObject({ ok: false });
		const into = canMove(roots(), 1, 4);
		expect(into.ok).toBe(false);
		expect(into.reason).toMatch(/own subfolders/);
		expect(canMove(roots(), 2, 4).ok).toBe(false);
	});

	it('refuses smart folders, shared folders and unknown ones', () => {
		expect(canMove(roots(), 3, 5).reason).toMatch(/smart/i);
		expect(canMove(roots(), 3, 6).ok).toBe(false);
		expect(canMove(roots(), 6, null).ok).toBe(false);
		expect(canMove(roots(), 3, 99).ok).toBe(false);
		expect(canMove(roots(), 99, null).ok).toBe(false);
	});

	it('keeps the whole tree within the depth limit', () => {
		next = 1;
		const list: FolderLike[] = [f('L1')];
		for (let i = 2; i <= MAX_DEPTH; i++) list.push(f(`L${i}`, i - 1));
		const other = f('Other with child');
		const child = f('Child', other.id);
		const roots = buildTree([...list, other, child]);
		// "Other" (2 levels) under L7 would reach level 9; under L6 it reaches 8.
		expect(canMove(roots, other.id, MAX_DEPTH - 1).ok).toBe(false);
		expect(canMove(roots, other.id, MAX_DEPTH - 2).ok).toBe(true);
		expect(canMove(roots, other.id, MAX_DEPTH).ok).toBe(false);
	});
});

describe('parentChoices', () => {
	it('lists my normal folders that still have room below them', () => {
		const choices = parentChoices(buildTree(sample()));
		expect(choices.map((c) => c.name)).toEqual([
			'Fiction',
			'Fantasy',
			'Epic',
			'Sci-fi',
			'Non-fiction'
		]);
	});
});

describe('the tree widget', () => {
	const roots = () => buildTree(sample());

	it('shows only the rows below open folders', () => {
		const closed = visibleRows(roots(), new Set());
		expect(closed.map((r) => r.node.folder.id)).toEqual([1, 5, 7, 6]);
		const open = visibleRows(roots(), new Set([1, 2]));
		expect(open.map((r) => r.node.folder.name)).toEqual([
			'Fiction',
			'Fantasy',
			'Epic',
			'Sci-fi',
			'Smart',
			'Non-fiction',
			'Shared by Bob'
		]);
		expect(open[1]).toMatchObject({ parentId: 1, posInSet: 1, setSize: 2 });
	});

	it('moves with the arrow keys', () => {
		const rows = visibleRows(roots(), new Set([1]));
		const open = new Set([1]);
		expect(treeKey(rows, open, 1, 'ArrowDown')).toEqual({ focus: 2 });
		expect(treeKey(rows, open, 2, 'ArrowUp')).toEqual({ focus: 1 });
		expect(treeKey(rows, open, 1, 'Home')).toEqual({ focus: 1 });
		expect(treeKey(rows, open, 1, 'End')).toEqual({ focus: 6 });
		expect(treeKey(rows, open, 1, 'ArrowUp')).toBeNull();
		expect(treeKey(rows, open, 6, 'ArrowDown')).toBeNull();
	});

	it('opens with Right, steps into the first child, closes with Left, goes to the parent', () => {
		const closed = new Set<number>();
		const rows = visibleRows(roots(), closed);
		expect(treeKey(rows, closed, 1, 'ArrowRight')).toEqual({ toggle: { id: 1, expand: true } });
		expect(treeKey(rows, closed, 5, 'ArrowRight')).toBeNull();

		const open = new Set([1]);
		const openRows = visibleRows(roots(), open);
		expect(treeKey(openRows, open, 1, 'ArrowRight')).toEqual({ focus: 2 });
		expect(treeKey(openRows, open, 1, 'ArrowLeft')).toEqual({ toggle: { id: 1, expand: false } });
		expect(treeKey(openRows, open, 3, 'ArrowLeft')).toEqual({ focus: 1 });
		expect(treeKey(openRows, open, 5, 'ArrowLeft')).toBeNull();
	});

	it('opens the folder with Enter and Space and ignores other keys', () => {
		const rows = visibleRows(roots(), new Set());
		expect(treeKey(rows, new Set(), 5, 'Enter')).toEqual({ open: 5 });
		expect(treeKey(rows, new Set(), 5, ' ')).toEqual({ open: 5 });
		expect(treeKey(rows, new Set(), 5, 'x')).toBeNull();
		expect(treeKey(rows, new Set(), 99, 'Enter')).toBeNull();
	});
});

describe('workFolderChoices', () => {
	it('lists my normal folders at any depth, not smart or shared ones', () => {
		next = 1;
		const list: FolderLike[] = [f('L1')];
		for (let i = 2; i <= MAX_DEPTH; i++) list.push(f(`L${i}`, i - 1));
		list.push(f('Smart', null, { kind: 'smart' }), f('Theirs', null, { mine: false }));
		const names = workFolderChoices(buildTree(list)).map((c) => c.name);
		expect(names).toHaveLength(MAX_DEPTH);
		expect(names).not.toContain('Smart');
		expect(names).not.toContain('Theirs');
	});
});
