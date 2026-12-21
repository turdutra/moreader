<script lang="ts">
	// /folders: the tree of my folders on the left (a drawer you open on a narrow screen), the
	// open folder on the right.
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import type { LibrarySummary } from '../../lib/api/libraries';
	import { listLibrarySummaries } from '../../lib/api/libraries';
	import { ageRatings } from '../../lib/api/organise';
	import FolderDialog from '../../lib/components/FolderDialog.svelte';
	import FolderTree from '../../lib/components/FolderTree.svelte';
	import { t } from '../../lib/i18n/index.svelte';
	import { folders, loadFolders, organisationOn } from '../../lib/organise/folders.svelte';
	import { session } from '../../lib/session.svelte';
	import { goto } from '$app/navigation';

	let { children } = $props();

	let creating = $state(false);
	let drawerOpen = $state(false);
	let libraries = $state<LibrarySummary[]>([]);
	const on = $derived(organisationOn());
	const selectedId = $derived.by(() => {
		const id = Number(page.params.id);
		return Number.isInteger(id) && id > 0 ? id : null;
	});

	onMount(() => {
		void loadFolders();
		listLibrarySummaries().then(
			(list) => (libraries = list),
			() => {}
		);
	});
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.folders') })}</title>
</svelte:head>

{#if !on}
	<div class="card">
		<h1>{t('common.folders')}</h1>
		<p class="muted">{t('web.folders.unavailable')}</p>
	</div>
{:else}
	<div class="shell">
		<aside class="side" aria-label={t('common.folders')}>
			<button
				class="btn secondary small drawer-toggle"
				type="button"
				aria-expanded={drawerOpen}
				aria-controls="folder-tree"
				onclick={() => (drawerOpen = !drawerOpen)}
			>
				{drawerOpen ? t('web.folders.hide') : t('web.folders.show')}
			</button>
			<div id="folder-tree" class={['tree-wrap', { open: drawerOpen }]}>
				<div class="tools">
					<button class="btn small" type="button" onclick={() => (creating = true)}>
						{t('common.newFolder')}
					</button>
				</div>
				{#if folders.error}<p class="alert" role="alert">{folders.error}</p>{/if}
				{#if folders.loading && !folders.loaded}
					<p class="muted" role="status">{t('common.loading')}</p>
				{:else}
					<FolderTree folders={folders.list} {selectedId} />
				{/if}
			</div>
		</aside>
		<section class="content">
			{@render children()}
		</section>
	</div>

	{#if creating}
		<FolderDialog
			{libraries}
			ageRatings={ageRatings(session.info)}
			onclose={() => (creating = false)}
			onsaved={(saved) => void goto(resolve('/folders/[id]', { id: String(saved.id) }))}
		/>
	{/if}
{/if}

<style>
	.shell {
		display: grid;
		grid-template-columns: minmax(13rem, 18rem) 1fr;
		gap: 1.5rem;
		align-items: start;
	}

	.side {
		position: sticky;
		top: 4.5rem;
		max-height: calc(100vh - 6rem);
		overflow-y: auto;
		padding: 0.75rem;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}

	.drawer-toggle {
		display: none;
	}

	.tools {
		margin-bottom: 0.6rem;
	}

	.content {
		min-width: 0;
	}

	/* A narrow screen: the tree is a drawer above the folder. */
	@media (max-width: 48rem) {
		.shell {
			grid-template-columns: 1fr;
		}

		.side {
			position: static;
			max-height: none;
		}

		.drawer-toggle {
			display: inline-block;
		}

		.tree-wrap:not(.open) {
			display: none;
		}

		.tree-wrap {
			margin-top: 0.6rem;
		}
	}
</style>
