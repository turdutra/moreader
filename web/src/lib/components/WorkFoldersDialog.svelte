<script lang="ts">
	// The folders of one book: tick the ones it belongs in (changes are saved at once), or make a
	// new one.
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import {
		addCollectionWorks,
		createCollection,
		removeCollectionWork,
		type FolderRef
	} from '../api/organise';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { folders, loadFolders, refreshFolders } from '../organise/folders.svelte';
	import { buildTree, workFolderChoices } from '../organise/tree';
	import Modal from './Modal.svelte';

	interface Props {
		workId: number;
		/** The book's title. */
		title: string;
		containing: FolderRef[];
		onchanged: (folders: FolderRef[]) => void;
		onclose: () => void;
	}

	let { workId, title, containing, onchanged, onclose }: Props = $props();

	let newName = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);

	onMount(() => void loadFolders());

	const choices = $derived(workFolderChoices(buildTree(folders.list)));
	const inside = $derived(new Set(containing.map((f) => f.id)));

	async function change(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		error = null;
		note = null;
		try {
			await action();
			void refreshFolders();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	function toggle(folder: FolderRef, on: boolean) {
		void change(async () => {
			if (on) {
				await addCollectionWorks(folder.id, [workId]);
				onchanged([...containing, folder]);
				note = t('web.workFolders.added', { name: folder.name });
			} else {
				await removeCollectionWork(folder.id, workId);
				onchanged(containing.filter((f) => f.id !== folder.id));
				note = t('web.workFolders.removed', { name: folder.name });
			}
		});
	}

	function create(event: SubmitEvent) {
		event.preventDefault();
		const name = newName.trim();
		if (name === '') return;
		void change(async () => {
			const made = await createCollection({ name, kind: 'folder' });
			await addCollectionWorks(made.id, [workId]);
			newName = '';
			onchanged([...containing, { id: made.id, name: made.name }]);
			note = t('web.workFolders.added', { name: made.name });
		});
	}
</script>

<Modal title={t('web.workFolders.title', { title })} {onclose}>
	{#if folders.loading && !folders.loaded}
		<p class="muted" role="status">{t('common.loadingFolders')}</p>
	{:else if folders.error}
		<p class="alert" role="alert">{folders.error}</p>
	{:else if choices.length === 0}
		<p class="muted">{t('web.workFolders.none')}</p>
	{/if}
	<fieldset>
		<legend class="visually-hidden">{t('web.workFolders.holding')}</legend>
		{#each choices as folder (folder.id)}
			<div class="opt" style:padding-left="{(folder.depth - 1) * 1.1}rem">
				<label>
					<input
						type="checkbox"
						checked={inside.has(folder.id)}
						disabled={busy}
						onchange={(e) => toggle({ id: folder.id, name: folder.name }, e.currentTarget.checked)}
					/>
					<span>{folder.name}</span>
				</label>
				{#if inside.has(folder.id)}
					<a href={resolve('/folders/[id]', { id: String(folder.id) })}>
						{t('common.open')}<span class="visually-hidden"> {folder.name}</span>
					</a>
				{/if}
			</div>
		{/each}
	</fieldset>
	<form class="row" onsubmit={create}>
		<label class="field grow">
			{t('common.newFolder')}
			<input bind:value={newName} maxlength="200" />
		</label>
		<button class="btn secondary" type="submit" disabled={busy || newName.trim() === ''}>
			{t('web.workFolders.createAndAdd')}
		</button>
	</form>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}
</Modal>

<style>
	fieldset {
		display: grid;
		gap: 0.25rem;
		margin: 0;
		padding: 0;
		border: 0;
		max-height: 40vh;
		overflow-y: auto;
	}

	.opt {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
	}

	label {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}

	.row {
		align-items: end;
	}

	.grow {
		flex: 1 1 12rem;
	}
</style>
