<script lang="ts">
	// The tree of my folders (and the ones others shared, marked): WAI-ARIA tree with arrow keys.
	// One row has tabindex 0 (the selected one, or the first); Right/Left open and close,
	// Enter goes to the folder.
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { tick, untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import type { CollectionInfo } from '../api/organise';
	import { t } from '../i18n/index.svelte';
	import { buildTree, pathTo, treeKey, visibleRows, type TreeNode } from '../organise/tree';

	interface Props {
		folders: CollectionInfo[];
		/** The folder that is open (highlighted, and its parents are opened). */
		selectedId?: number | null;
	}

	let { folders, selectedId = null }: Props = $props();

	const roots = $derived(buildTree(folders));
	// The way to the selected folder starts open (and opens again when another one is selected).
	const expanded = new SvelteSet<number>(
		untrack(() => (selectedId === null ? [] : pathTo(buildTree(folders), selectedId).slice(0, -1)))
	);
	let focused = $state<number | null>(null);
	let treeEl: HTMLElement | undefined = $state();

	// Open the way to the selected folder.
	$effect(() => {
		const id = selectedId;
		const tree = roots;
		if (id === null) return;
		untrack(() => {
			for (const t of pathTo(tree, id).slice(0, -1)) expanded.add(t);
		});
	});

	const rows = $derived(visibleRows(roots, expanded));
	/** The row that can be reached with Tab. */
	const tabStop = $derived(
		(focused !== null && rows.some((r) => r.node.folder.id === focused)
			? focused
			: selectedId !== null && rows.some((r) => r.node.folder.id === selectedId)
				? selectedId
				: rows[0]?.node.folder.id) ?? null
	);

	async function focusRow(id: number) {
		focused = id;
		await tick();
		treeEl?.querySelector<HTMLElement>(`[data-folder="${id}"]`)?.focus();
	}

	function setOpen(id: number, open: boolean) {
		if (open) expanded.add(id);
		else expanded.delete(id);
	}

	function onKeydown(event: KeyboardEvent, id: number) {
		if (event.altKey || event.ctrlKey || event.metaKey) return;
		const result = treeKey(rows, expanded, id, event.key);
		if (!result) return;
		event.preventDefault();
		if (result.toggle) setOpen(result.toggle.id, result.toggle.expand);
		if (result.focus !== undefined) void focusRow(result.focus);
		if (result.open !== undefined) void goto(resolve('/folders/[id]', { id: String(result.open) }));
	}

	function badge(node: TreeNode<CollectionInfo>): string | null {
		const f = node.folder;
		if (!f.mine) return t('web.tree.sharedBy', { owner: f.owner ?? t('web.tree.someone') });
		if (f.kind === 'smart') return t('web.tree.smart');
		if (f.ordered) return t('web.tree.list');
		return null;
	}
</script>

{#if roots.length === 0}
	<p class="muted small">{t('common.noFolders')}</p>
{:else}
	<ul role="tree" aria-label={t('web.tree.folders')} bind:this={treeEl}>
		{#each rows as row (row.node.folder.id)}
			<li
				role="treeitem"
				data-folder={row.node.folder.id}
				aria-level={row.node.depth}
				aria-posinset={row.posInSet}
				aria-setsize={row.setSize}
				aria-expanded={row.node.children.length > 0 ? expanded.has(row.node.folder.id) : undefined}
				aria-selected={selectedId === row.node.folder.id}
				tabindex={tabStop === row.node.folder.id ? 0 : -1}
				style:--depth={row.node.depth - 1}
				class={{ current: selectedId === row.node.folder.id }}
				onkeydown={(e) => {
					if (e.target === e.currentTarget) onKeydown(e, row.node.folder.id);
				}}
				onfocus={(e) => {
					if (e.target === e.currentTarget) focused = row.node.folder.id;
				}}
			>
				{#if row.node.children.length > 0}
					<button
						class="twisty"
						type="button"
						tabindex="-1"
						aria-label={t(
							expanded.has(row.node.folder.id) ? 'web.tree.closeNamed' : 'web.tree.openNamed',
							{ name: row.node.folder.name }
						)}
						onclick={() => setOpen(row.node.folder.id, !expanded.has(row.node.folder.id))}
					>
						<span aria-hidden="true">{expanded.has(row.node.folder.id) ? '▾' : '▸'}</span>
					</button>
				{:else}
					<span class="twisty spacer" aria-hidden="true"></span>
				{/if}
				<a
					href={resolve('/folders/[id]', { id: String(row.node.folder.id) })}
					tabindex="-1"
					aria-current={selectedId === row.node.folder.id ? 'page' : undefined}
				>
					<span class="name">{row.node.folder.name}</span>
					{#if badge(row.node)}<span class="tag">{badge(row.node)}</span>{/if}
					{#if row.node.folder.kind === 'folder' && typeof row.node.folder.work_count === 'number'}
						<span class="count muted">{row.node.folder.work_count}</span>
					{/if}
				</a>
			</li>
		{/each}
	</ul>
{/if}

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		align-items: center;
		padding-left: calc(var(--depth) * 1rem);
		border-radius: var(--radius-sm);
	}

	li:hover {
		background: var(--accent-soft);
	}

	li.current {
		background: var(--accent-soft);
		font-weight: 600;
	}

	.twisty {
		flex: none;
		width: 1.6rem;
		height: 1.6rem;
		padding: 0;
		border: 0;
		background: transparent;
		color: var(--muted);
		cursor: pointer;
	}

	.spacer {
		display: inline-block;
		cursor: default;
	}

	a {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.3rem 0.4rem 0.3rem 0;
		color: var(--text);
		text-decoration: none;
	}

	.name {
		overflow-wrap: anywhere;
	}

	.tag {
		flex: none;
		padding: 0 0.4rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		color: var(--muted);
		font-size: 0.7rem;
		font-weight: 600;
		text-transform: uppercase;
	}

	.count {
		margin-left: auto;
		font-size: 0.8rem;
	}

	.small {
		font-size: 0.9rem;
	}
</style>
