<script lang="ts">
	// The shelves of one book: tick the ones it belongs on (changes are saved at once), or make a
	// new one.
	import { onMount } from 'svelte';
	import {
		addCollectionWorks,
		createCollection,
		removeCollectionWork,
		type FolderRef
	} from '../api/organise';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { shelvesOf } from '../library/shelves';
	import { folders, loadFolders, refreshFolders } from '../organise/folders.svelte';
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

	const choices = $derived(shelvesOf(folders.list));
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

	function toggle(shelf: FolderRef, on: boolean) {
		void change(async () => {
			if (on) {
				await addCollectionWorks(shelf.id, [workId]);
				onchanged([...containing, shelf]);
				note = t('web.workShelves.added', { name: shelf.name });
			} else {
				await removeCollectionWork(shelf.id, workId);
				onchanged(containing.filter((f) => f.id !== shelf.id));
				note = t('web.workShelves.removed', { name: shelf.name });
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
			note = t('web.workShelves.added', { name: made.name });
		});
	}
</script>

<Modal title={t('web.workShelves.title', { title })} {onclose}>
	{#if folders.loading && !folders.loaded}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if folders.error}
		<p class="alert" role="alert">{folders.error}</p>
	{:else if choices.length === 0}
		<p class="muted">{t('common.noShelves')}</p>
	{/if}
	<fieldset>
		<legend class="visually-hidden">{t('common.shelves')}</legend>
		{#each choices as shelf (shelf.id)}
			<label>
				<input
					type="checkbox"
					checked={inside.has(shelf.id)}
					disabled={busy}
					onchange={(e) => toggle({ id: shelf.id, name: shelf.name }, e.currentTarget.checked)}
				/>
				<span>{shelf.name}</span>
			</label>
		{/each}
	</fieldset>
	<form class="row" onsubmit={create}>
		<label class="field grow">
			{t('common.newShelf')}
			<input bind:value={newName} maxlength="200" />
		</label>
		<button class="btn secondary" type="submit" disabled={busy || newName.trim() === ''}>
			{t('common.add')}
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
