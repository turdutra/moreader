<script lang="ts">
	// "Save this filter": a name for it; it is a smart folder underneath (ADR 0036).
	import { createCollection } from '../../api/organise';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { refreshFolders } from '../../organise/folders.svelte';
	import Modal from '../Modal.svelte';

	interface Props {
		filter: unknown;
		onclose: () => void;
		onsaved: (name: string) => void;
	}

	let { filter, onclose, onsaved }: Props = $props();

	let name = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (busy || name.trim() === '') return;
		busy = true;
		error = null;
		try {
			const made = await createCollection({ name: name.trim(), kind: 'smart', filter });
			void refreshFolders();
			onsaved(made.name);
			onclose();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={t('common.saveThisFilter')} {onclose}>
	<form onsubmit={submit}>
		<label class="field">
			{t('common.name')}
			<input bind:value={name} maxlength="200" required />
		</label>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		<div class="row">
			<button class="btn" type="submit" disabled={busy || name.trim() === ''}>
				{t('common.save')}
			</button>
			<button class="btn secondary" type="button" onclick={onclose}>{t('common.cancel')}</button>
		</div>
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.9rem;
	}
</style>
