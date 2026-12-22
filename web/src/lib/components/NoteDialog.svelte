<script lang="ts">
	// What is being saved as a clipping, with an optional note (ADR 0023). The note field is not
	// focused: on a touch screen the keyboard stays closed and Save is one tap away. A typed note
	// is not thrown away without asking, and a refused save keeps it.
	import type { Snippet } from 'svelte';
	import { t } from '../i18n/index.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		title: string;
		/** What is being saved: the words, the page, the time. */
		children: Snippet;
		busy?: boolean;
		/** Why the last save failed. */
		error?: string | null;
		onsave: (note: string) => void;
		onclose: () => void;
	}

	let { title, children, busy = false, error = null, onsave, onclose }: Props = $props();

	let note = $state('');
	/** Asking before a typed note is thrown away. */
	let confirming = $state(false);

	function mayClose(): boolean {
		if (note.trim() === '') return true;
		confirming = true;
		return false;
	}
</script>

<Modal {title} {onclose} guard={mayClose} ownKeys>
	<form
		onsubmit={(e) => {
			e.preventDefault();
			if (!busy) onsave(note);
		}}
	>
		{@render children()}
		<label class="field">
			<span>{t('common.addNoteOptional')}</span>
			<textarea rows="3" maxlength="4000" bind:value={note}></textarea>
		</label>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		{#if confirming}
			<div class="row" role="group" aria-label={t('web.clippings.discardNote')}>
				<span>{t('web.clippings.discardNote')}</span>
				<button class="btn danger" type="button" onclick={onclose}>
					{t('web.journal.discard')}
				</button>
				<button class="btn secondary" type="button" onclick={() => (confirming = false)}>
					{t('web.journal.keepWriting')}
				</button>
			</div>
		{/if}
		<div class="row">
			<button class="btn" type="submit" disabled={busy} data-autofocus>{t('common.save')}</button>
			<button class="btn secondary" type="button" onclick={() => mayClose() && onclose()}>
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
</style>
