<script lang="ts">
	// The shelves of a book on its page (ADR 0036): chips that filter the Library, and "+ Add".
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import type { FolderRef } from '../api/organise';
	import { t } from '../i18n/index.svelte';
	import { remember } from '../library/remember';
	import { shelfName } from '../library/shelves';
	import { folders, loadFolders } from '../organise/folders.svelte';
	import ShelvesDialog from './ShelvesDialog.svelte';

	interface Props {
		workId: number;
		/** The book's title. */
		title: string;
		/** My folders that hold it. */
		containing: FolderRef[];
		onchanged: (folders: FolderRef[]) => void;
	}

	let { workId, title, containing, onchanged }: Props = $props();

	let adding = $state(false);

	onMount(() => void loadFolders());

	/** With the path of a folder inside another, by name. */
	const shown = $derived(
		containing
			.map((f) => ({ id: f.id, name: shelfName(folders.list, f.id) ?? f.name }))
			.sort((a, b) => a.name.localeCompare(b.name))
	);
</script>

<section aria-labelledby="shelves-h">
	<h2 id="shelves-h">{t('common.shelves')}</h2>
	<ul>
		{#each shown as shelf (shelf.id)}
			<li>
				<a
					class="chip"
					href="{resolve('/')}?shelf={shelf.id}"
					onclick={() => remember('shelf', [shelf.id])}
				>
					{shelf.name}
				</a>
			</li>
		{/each}
		<li>
			<button
				class="add"
				type="button"
				aria-haspopup="dialog"
				aria-label="{t('common.add')}: {t('common.shelves')}"
				onclick={() => (adding = true)}
			>
				<span aria-hidden="true">+</span>
				{t('common.add')}
			</button>
		</li>
	</ul>
</section>

{#if adding}
	<ShelvesDialog {workId} {title} {containing} {onchanged} onclose={() => (adding = false)} />
{/if}

<style>
	section {
		margin-bottom: var(--space-3);
	}

	h2 {
		margin: 0 0 0.4rem;
		font-family: var(--font-ui);
		font-size: var(--text-base);
		font-weight: var(--weight-bold);
	}

	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.chip,
	.add {
		display: inline-block;
		padding: 0.3rem 0.8rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}

	.chip {
		border-color: var(--accent);
		background: var(--accent);
		color: var(--accent-text);
		font-weight: var(--weight-bold);
		text-decoration: none;
	}

	.chip:hover {
		background: var(--accent-hover);
		color: var(--accent-text);
	}

	.add {
		background: none;
		color: var(--text);
		cursor: pointer;
	}

	.add:hover {
		background: var(--accent-soft);
	}
</style>
