<script lang="ts">
	// The Folders view of the Library: every folder with how many of its books the chips match (0
	// greyed, never removed). A smart folder's own rules show as locked chips.
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { SvelteMap } from 'svelte/reactivity';
	import type { LibrarySummary } from '../../api/libraries';
	import { ageRatings, type CollectionInfo } from '../../api/organise';
	import { listWorks } from '../../api/works';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { folderFilter, pooled } from '../../library/counts';
	import { chipsActive, type ViewState } from '../../library/view';
	import { describeCondition, parseFilter } from '../../organise/filter';
	import { folders, loadFolders } from '../../organise/folders.svelte';
	import { buildTree, type TreeNode } from '../../organise/tree';
	import { session } from '../../session.svelte';
	import { buildQuery } from '../../url';
	import FolderDialog from '../FolderDialog.svelte';

	let { filter, libraries }: { filter: ViewState; libraries: LibrarySummary[] } = $props();

	let creating = $state(false);
	const counts = new SvelteMap<number, number>();
	let failure = $state<string | null>(null);

	onMount(() => void loadFolders());

	function flatten(
		nodes: TreeNode<CollectionInfo>[],
		out: { folder: CollectionInfo; depth: number }[] = []
	) {
		for (const node of nodes) {
			out.push({ folder: node.folder, depth: node.depth });
			flatten(node.children, out);
		}
		return out;
	}

	const rows = $derived.by(() => {
		const all = flatten(buildTree(folders.list));
		const wanted = filter.q.trim().toLocaleLowerCase();
		return wanted === ''
			? all
			: all
					.filter((r) => r.folder.name.toLocaleLowerCase().includes(wanted))
					.map((r) => ({ ...r, depth: 1 }));
	});

	const carry = $derived(buildQuery({ kind: filter.kind, filter: filter.filter }));
	const narrowed = $derived(chipsActive(filter) || filter.library !== null);

	/** A plain folder says its count itself; a smart one, or any with chips, is asked. */
	const asked = (f: CollectionInfo) => narrowed || f.kind === 'smart';

	let generation = 0;
	$effect(() => {
		const list = folders.list;
		const { kind, filter: custom, library } = filter;
		const mine = ++generation;
		untrack(() => {
			counts.clear();
			failure = null;
			void pooled(list.filter(asked), 4, async (folder) => {
				if (mine !== generation) return;
				try {
					const page = await listWorks({
						filter: JSON.stringify(folderFilter(folder, { kind, filter: custom })),
						libraryId: library ?? undefined,
						limit: 1
					});
					if (mine === generation) counts.set(folder.id, page.total);
				} catch (e) {
					if (mine === generation) failure = errorMessage(e);
				}
			});
		});
	});

	function countOf(f: CollectionInfo): number | null {
		if (asked(f)) return counts.get(f.id) ?? null;
		return typeof f.work_count === 'number' ? f.work_count : null;
	}

	function rules(f: CollectionInfo): string[] {
		const parsed = f.kind === 'smart' && f.filter ? parseFilter(f.filter) : null;
		return (parsed?.model?.conditions ?? []).map((c) =>
			describeCondition(c, {
				library: (id) => libraries.find((l) => l.id === id)?.name ?? `#${id}`
			})
		);
	}
</script>

<p class="tools">
	<button class="btn small secondary" type="button" onclick={() => (creating = true)}>
		{t('common.newFolder')}
	</button>
</p>

{#if folders.error}<p class="alert" role="alert">{folders.error}</p>{/if}
{#if failure}<p class="alert" role="alert">{failure}</p>{/if}

{#if folders.loading && !folders.loaded}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if rows.length === 0}
	<div class="card empty" data-testid="empty">
		<h2>{t('common.noFolders')}</h2>
		<p class="muted">{t('web.folders.intro')}</p>
	</div>
{:else}
	<ul class="folders" data-testid="folder-list">
		{#each rows as row (row.folder.id)}
			<li class={{ zero: countOf(row.folder) === 0 }} style:--depth={row.depth - 1}>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, plus a query -->
				<a href="{resolve('/folders/[id]', { id: String(row.folder.id) })}{carry}">
					<span class="name">{row.folder.name}</span>
					{#if row.folder.kind === 'smart'}<span class="badge">
							{t('web.folder.smartBadge')}
						</span>{/if}
					{#if row.folder.ordered}<span class="badge">{t('web.folder.listBadge')}</span>{/if}
					{#if !row.folder.mine}<span class="badge">{t('web.folder.sharedBadge')}</span>{/if}
					{#if countOf(row.folder) !== null}
						<span class="count muted">
							{t('common.books', { count: countOf(row.folder) ?? 0 })}
						</span>
					{/if}
				</a>
				{#each rules(row.folder) as rule, i (i)}
					<span class="locked" title={t('web.library.lockedRule')}>🔒 {rule}</span>
				{/each}
			</li>
		{/each}
	</ul>
{/if}

{#if creating}
	<FolderDialog
		{libraries}
		ageRatings={ageRatings(session.info)}
		onclose={() => (creating = false)}
		onsaved={(saved) => void goto(resolve('/folders/[id]', { id: String(saved.id) }))}
	/>
{/if}

<style>
	.tools {
		text-align: right;
		margin: 0 0 0.75rem;
	}

	.folders {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		align-items: center;
		margin-left: calc(var(--depth) * 1.25rem);
		padding: 0.5rem 0.75rem;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	li.zero {
		opacity: 0.55;
	}

	a {
		display: flex;
		flex: 1 1 12rem;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		color: var(--text);
		text-decoration: none;
	}

	a:hover .name {
		color: var(--accent);
	}

	.name {
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.badge {
		font-size: var(--text-xs);
		padding: 0 0.45rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		color: var(--muted);
	}

	.count {
		margin-left: auto;
		font-size: var(--text-sm);
		font-variant-numeric: tabular-nums;
	}

	.locked {
		padding: 0.1rem 0.6rem;
		border: 1px dashed var(--border-strong);
		border-radius: var(--radius-pill);
		font-size: var(--text-xs);
		color: var(--muted);
	}

	.empty {
		text-align: center;
		padding: 2.5rem 1rem;
	}
</style>
