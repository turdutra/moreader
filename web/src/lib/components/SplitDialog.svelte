<script lang="ts">
	// Move one format of a book into a book of its own (admins).
	import { untrack } from 'svelte';
	import { splitItem } from '../api/metadata';
	import { formatsOf, type LoadedItem } from '../bookPage';
	import { basename, errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		items: LoadedItem[];
		/** The format left; `workId` is the new book. */
		onsplit: (workId: number) => void;
		onclose: () => void;
	}

	let { items, onsplit, onclose }: Props = $props();

	const formats = $derived(formatsOf(items));
	let chosen = $state(untrack(() => String(formatsOf(items)[0]?.item.id ?? '')));
	let busy = $state(false);
	let error = $state<string | null>(null);

	const filesOf = (id: number) =>
		(items.find((i) => i.item.id === id)?.files ?? []).map((f) => basename(f.path));

	async function split(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const done = await splitItem(Number(chosen));
			onsplit(done.work_id);
			onclose();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={t('web.split.title')} {onclose}>
	<form onsubmit={split}>
		<fieldset>
			<legend class="visually-hidden">{t('web.split.move')}</legend>
			{#each formats as format (format.item.id)}
				<label>
					<input type="radio" name="format" value={String(format.item.id)} bind:group={chosen} />
					<span><strong>{format.label}</strong></span>
					<span class="muted">
						{filesOf(format.item.id).slice(0, 2).join(', ')}
						{filesOf(format.item.id).length > 2 ? '…' : ''}
					</span>
				</label>
			{/each}
		</fieldset>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		<div class="row">
			<button class="btn" type="submit" disabled={busy || chosen === ''}>
				{t('web.split.button')}
			</button>
			<button class="btn secondary" type="button" onclick={onclose}>{t('common.cancel')}</button>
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

	label {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.6rem;
		align-items: baseline;
		overflow-wrap: anywhere;
	}
</style>
