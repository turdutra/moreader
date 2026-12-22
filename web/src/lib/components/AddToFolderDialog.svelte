<script lang="ts">
	// "Add to folder": pick one of my (normal) folders, or make a new one, and put the works in it.
	import { onMount } from 'svelte';
	import { createCollection, type CollectionInfo } from '../api/organise';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { addMany, sum } from '../library/actions';
	import { folders, loadFolders, refreshFolders } from '../organise/folders.svelte';
	import { buildTree, workFolderChoices } from '../organise/tree';
	import Modal from './Modal.svelte';

	interface Props {
		workIds: number[];
		/** Said in the heading: a book's title, or "3 books". */
		what: string;
		onclose: () => void;
		/** The works are in the folder: a sentence for the page to show. */
		ondone: (message: string, folder: CollectionInfo | { id: number; name: string }) => void;
		/**
		 * More than 500 works and a later request failed: these went in, and the sentence says so.
		 */
		onpartial?: (done: number[], message: string) => void;
		/** Folders that already hold the work (single work): marked in the list. */
		containing?: number[];
	}

	let { workIds, what, onclose, ondone, onpartial, containing = [] }: Props = $props();

	const NEW = 'new';
	let choice = $state<string>('');
	let newName = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	onMount(() => void loadFolders());

	const choices = $derived(workFolderChoices(buildTree(folders.list)));
	const ready = $derived(choice === NEW ? newName.trim() !== '' : choice !== '');

	/** The sentence for the page after the works went in. */
	function addedMessage(added: number, already: number, folder: string): string {
		if (added === 0)
			return t(
				workIds.length === 1
					? 'web.folderDialog.addedAlreadyOne'
					: 'web.folderDialog.addedAlreadyMany',
				{ what, folder }
			);
		if (added === 1 && workIds.length === 1)
			return t('web.folderDialog.addedOne', { what, folder });
		const books = t('common.books', { count: added });
		return already > 0
			? t('web.folderDialog.addedManySome', { books, folder, count: already })
			: t('web.folderDialog.addedMany', { books, folder });
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!ready || busy) return;
		busy = true;
		error = null;
		try {
			let target: { id: number; name: string };
			if (choice === NEW) {
				const made = await createCollection({ name: newName.trim(), kind: 'folder' });
				target = { id: made.id, name: made.name };
			} else {
				const id = Number(choice);
				target = {
					id,
					name: choices.find((c) => c.id === id)?.name ?? t('web.folderDialog.theFolder')
				};
			}
			const result = await addMany(target.id, workIds);
			void refreshFolders();
			if (result.error !== undefined) {
				if (result.done.length === 0 || !onpartial) throw result.error;
				onpartial(
					result.done,
					t('web.library.partly', {
						done: result.done.length,
						total: workIds.length,
						error: errorMessage(result.error)
					})
				);
				onclose();
				return;
			}
			const added = sum(result.results);
			const already = workIds.length - result.gone.length - added;
			ondone(addedMessage(added, already, target.name), target);
			onclose();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={t('web.folderDialog.addTitle', { what })} {onclose}>
	<form onsubmit={submit}>
		{#if folders.loading && !folders.loaded}
			<p class="muted" role="status">{t('common.loadingFolders')}</p>
		{:else if folders.error}
			<p class="alert" role="alert">{folders.error}</p>
		{/if}

		<fieldset>
			<legend class="visually-hidden">{t('common.folder')}</legend>
			{#each choices as folder (folder.id)}
				<label class="opt" style:padding-left="{(folder.depth - 1) * 1.1}rem">
					<input type="radio" name="folder" value={String(folder.id)} bind:group={choice} />
					<span>{folder.name}</span>
					{#if containing.includes(folder.id)}<span class="muted small">
							{t('web.folderDialog.alreadyIn')}
						</span>{/if}
				</label>
			{/each}
			<label class="opt">
				<input type="radio" name="folder" value={NEW} bind:group={choice} />
				<span>{t('web.folderDialog.newOption')}</span>
			</label>
		</fieldset>

		{#if choice === NEW}
			<label class="field">
				{t('web.folderDialog.newName')}
				<input bind:value={newName} maxlength="200" required />
			</label>
		{/if}

		{#if error}<p class="alert" role="alert">{error}</p>{/if}

		<div class="row">
			<button class="btn" type="submit" disabled={!ready || busy}>{t('common.add')}</button>
			<button class="btn secondary" type="button" onclick={onclose}>{t('common.cancel')}</button>
		</div>
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.9rem;
	}

	fieldset {
		display: grid;
		gap: 0.1rem;
		margin: 0;
		padding: 0;
		border: 0;
		max-height: 40vh;
		overflow-y: auto;
	}

	.opt {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding-block: 0.3rem;
		cursor: pointer;
	}

	.small {
		font-size: 0.85rem;
	}
</style>
