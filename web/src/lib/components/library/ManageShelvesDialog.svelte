<script lang="ts">
	// Rename and delete my shelves, or my saved filters (ADR 0036). Opened from the Filter dialog.
	import {
		deleteCollection,
		moveCollection,
		updateCollection,
		type CollectionInfo
	} from '../../api/organise';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { insideOf, savedFiltersOf, shelvesOf, type Shelf } from '../../library/shelves';
	import { folders, refreshFolders } from '../../organise/folders.svelte';
	import Modal from '../Modal.svelte';
	import PencilIcon from '../PencilIcon.svelte';
	import TrashIcon from '../TrashIcon.svelte';

	interface Props {
		/** Shelves (`folder`) or saved filters (`smart`). */
		kind: 'folder' | 'smart';
		onclose: () => void;
		/** These are gone (a folder takes what is inside it along). */
		ondeleted?: (ids: number[]) => void;
	}

	let { kind, onclose, ondeleted }: Props = $props();

	const rows = $derived(kind === 'folder' ? shelvesOf(folders.list) : savedFiltersOf(folders.list));

	let editing = $state<{ id: number; name: string; ordered: boolean } | null>(null);
	let deleting = $state<number | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);

	/** What is inside the one about to be deleted. */
	const inside = $derived(deleting === null ? [] : insideOf(folders.list, deleting));

	const info = (id: number): CollectionInfo | undefined => folders.list.find((f) => f.id === id);

	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		error = null;
		try {
			await action();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			// Also after a half done change.
			await refreshFolders();
			busy = false;
		}
	}

	function edit(shelf: Shelf) {
		deleting = null;
		editing = { id: shelf.id, name: shelf.name, ordered: shelf.ordered };
	}

	function save(event: SubmitEvent, shelf: Shelf) {
		event.preventDefault();
		if (!editing) return;
		const { id, ordered } = editing;
		const name = editing.name.trim();
		const renamed = name !== '' && name !== shelf.name;
		const reordered = kind === 'folder' && ordered !== shelf.ordered;
		if (!renamed && !reordered) {
			editing = null;
			return;
		}
		void run(async () => {
			const inside = info(id)?.parent_id !== null && info(id)?.parent_id !== undefined;
			await updateCollection(id, {
				...(renamed ? { name } : {}),
				...(reordered ? { ordered } : {})
			});
			// A renamed folder has a name of its own, at the top of the tree.
			if (renamed && inside) await moveCollection(id, null);
			editing = null;
		});
	}

	function remove(shelf: Shelf) {
		void run(async () => {
			const gone = folders.list.filter((f) => {
				for (let at: CollectionInfo | undefined = f; at; at = info(at.parent_id ?? -1))
					if (at.id === shelf.id) return true;
				return false;
			});
			await deleteCollection(shelf.id);
			deleting = null;
			ondeleted?.(gone.map((f) => f.id));
		});
	}
</script>

<Modal
	title={kind === 'folder' ? t('web.filter.editShelves') : t('web.filter.editSaved')}
	{onclose}
>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if rows.length === 0}
		<p class="muted">{kind === 'folder' ? t('common.noShelves') : t('web.filter.noSaved')}</p>
	{/if}
	<ul>
		{#each rows as shelf (shelf.id)}
			<li>
				{#if editing?.id === shelf.id}
					<form onsubmit={(e) => save(e, shelf)}>
						<label class="field">
							{t('common.name')}
							<!-- svelte-ignore a11y_autofocus -->
							<input bind:value={editing.name} maxlength="200" required autofocus />
						</label>
						{#if kind === 'folder'}
							<label class="check">
								<input type="checkbox" bind:checked={editing.ordered} />
								{t('common.keepMyOrder')}
							</label>
						{/if}
						<div class="row">
							<button class="btn small" type="submit" disabled={busy}>{t('common.save')}</button>
							<button class="btn secondary small" type="button" onclick={() => (editing = null)}>
								{t('common.cancel')}
							</button>
						</div>
					</form>
				{:else if deleting === shelf.id}
					<div role="group" aria-label={t('common.deleteNamed', { name: shelf.name })}>
						<p>
							{kind === 'folder'
								? t('common.deleteShelfQuestion', { name: shelf.name })
								: t('common.deleteFilterQuestion', { name: shelf.name })}
						</p>
						{#if inside.length > 0}
							<p>{t('common.deleteShelfInside', { names: inside.join(', ') })}</p>
						{/if}
						<div class="row">
							<button
								class="btn danger small"
								type="button"
								disabled={busy}
								onclick={() => remove(shelf)}
							>
								{t('common.delete')}
							</button>
							<button class="btn secondary small" type="button" onclick={() => (deleting = null)}>
								{t('common.cancel')}
							</button>
						</div>
					</div>
				{:else}
					<span class="name">{shelf.name}</span>
					<button
						class="btn secondary small"
						type="button"
						aria-label={t('common.renameNamed', { name: shelf.name })}
						title={t('common.rename')}
						onclick={() => edit(shelf)}
					>
						<PencilIcon />
					</button>
					<button
						class="btn secondary small"
						type="button"
						aria-label={t('common.deleteNamed', { name: shelf.name })}
						title={t('common.delete')}
						onclick={() => {
							editing = null;
							deleting = shelf.id;
						}}
					>
						<TrashIcon />
					</button>
				{/if}
			</li>
		{/each}
	</ul>
</Modal>

<style>
	ul {
		display: grid;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		display: flex;
		gap: 0.4rem;
		align-items: center;
		padding-block: 0.5rem;
		border-bottom: 1px solid var(--border);
	}

	li > form,
	li > div {
		display: grid;
		flex: 1;
		gap: 0.5rem;
	}

	li p {
		margin: 0;
		overflow-wrap: anywhere;
	}

	.name {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.check {
		display: flex;
		gap: 0.4rem;
		align-items: center;
	}
</style>
