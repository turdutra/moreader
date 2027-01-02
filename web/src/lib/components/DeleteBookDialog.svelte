<script lang="ts">
	// Put a book, or one format of it, in the trash (admins, ADR 0030). It names every file that
	// will move, and says that the book goes for everybody.
	import { untrack } from 'svelte';
	import { deleteItems } from '../api/trash';
	import { deleteChoices, type LoadedItem } from '../bookPage';
	import { errorMessage, formatBytes } from '../format';
	import { t } from '../i18n/index.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		title: string;
		items: LoadedItem[];
		/** Delete this one item and offer nothing else (two copies of one format). */
		only?: number;
		/** The items are in the trash; `whole`: nothing of the book is left. */
		ondeleted: (itemIds: number[], whole: boolean) => void;
		onclose: () => void;
	}

	let { title, items, only, ondeleted, onclose }: Props = $props();

	const choices = $derived(deleteChoices(items, only));
	// With several choices none is made beforehand.
	let chosen = $state(
		untrack(() => {
			const all = deleteChoices(items, only);
			return all.length === 1 ? all[0].id : '';
		})
	);
	const choice = $derived(choices.find((c) => c.id === chosen) ?? null);
	let busy = $state(false);
	let error = $state<string | null>(null);

	async function remove(event: SubmitEvent) {
		event.preventDefault();
		if (!choice || busy) return;
		busy = true;
		error = null;
		try {
			await deleteItems(choice.itemIds);
			ondeleted(choice.itemIds, choice.whole);
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={t('common.deleteBookTitle', { title })} {onclose}>
	<form onsubmit={remove}>
		{#if choices.length > 1}
			<fieldset>
				<legend>{t('common.deleteBookWhich')}</legend>
				{#each choices as c (c.id)}
					<label>
						<input type="radio" name="what" value={c.id} bind:group={chosen} />
						<strong>{c.label}</strong>
						<span class="muted">{formatBytes(c.size)}</span>
					</label>
				{/each}
			</fieldset>
		{/if}
		{#if choice}
			<ul data-testid="delete-files">
				{#each choice.files as file (file.id)}
					<li><code>{file.path}</code> <span class="muted">{formatBytes(file.size)}</span></li>
				{/each}
			</ul>
			<p>{choice.whole ? t('common.deleteBookBody') : t('common.deleteFormatBody')}</p>
			{#if choice.error}<p class="alert" role="alert">{choice.error}</p>{/if}
		{/if}
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		<div class="row">
			<button class="btn danger" type="submit" disabled={busy || !choice || choice.error !== null}>
				{t('common.moveToTrash')}
			</button>
			<button class="btn secondary" type="button" onclick={onclose} data-autofocus>
				{t('common.cancel')}
			</button>
		</div>
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.75rem;
	}

	fieldset {
		display: grid;
		gap: 0.4rem;
		margin: 0;
		padding: 0;
		border: 0;
	}

	legend {
		padding: 0 0 0.4rem;
	}

	label {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.6rem;
		align-items: baseline;
		cursor: pointer;
	}

	ul {
		margin: 0;
		padding-left: 1.2rem;
		max-height: 12rem;
		overflow-y: auto;
		overflow-wrap: anywhere;
		font-size: 0.85rem;
	}

	p {
		margin: 0;
	}
</style>
