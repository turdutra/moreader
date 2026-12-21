<script lang="ts">
	// "Send to e-reader": mail a file of this book to one of my saved addresses (ADR 0014). Only
	// offered when the server can send mail. Says what happened, including "too many today" (429).
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { ApiError } from '../api/client';
	import { listEreaders, sendFileToEreader, type Ereader } from '../api/organise';
	import type { FileInfo } from '../api/works';
	import { basename, errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { sendFailureMessage } from '../organise/send';
	import Modal from './Modal.svelte';

	/** The files an e-reader takes. */
	let { files, onclose }: { files: FileInfo[]; onclose: () => void } = $props();

	let ereaders = $state<Ereader[] | null>(null);
	let loadError = $state<string | null>(null);
	let ereaderId = $state('');
	let fileId = $state('');
	let busy = $state(false);
	let result = $state<{ ok: boolean; text: string } | null>(null);

	onMount(async () => {
		fileId = files[0] ? String(files[0].id) : '';
		try {
			ereaders = await listEreaders();
			ereaderId = ereaders[0] ? String(ereaders[0].id) : '';
		} catch (e) {
			loadError = errorMessage(e);
		}
	});

	async function send(event: SubmitEvent) {
		event.preventDefault();
		if (busy || ereaderId === '' || fileId === '') return;
		busy = true;
		result = null;
		try {
			const name = await sendFileToEreader(Number(fileId), Number(ereaderId));
			result = {
				ok: true,
				text: t('web.sendDialog.sent', { name: name || t('web.sendDialog.yourEreader') })
			};
		} catch (e) {
			result = {
				ok: false,
				text: e instanceof ApiError ? sendFailureMessage(e) : errorMessage(e)
			};
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={t('common.sendToEreaderTitle')} {onclose}>
	<form onsubmit={send}>
		{#if loadError}
			<p class="alert" role="alert">{loadError}</p>
		{:else if ereaders === null}
			<p class="muted" role="status">{t('common.loading')}</p>
		{:else if ereaders.length === 0}
			<p class="muted">
				{t('web.sendDialog.noneBefore')}
				<a href={resolve('/settings')}>{t('common.settings')}</a>.
			</p>
		{:else}
			<label class="field">
				{t('common.sendTo')}
				<select bind:value={ereaderId}>
					{#each ereaders as e (e.id)}
						<option value={String(e.id)}>{e.name} ({e.email})</option>
					{/each}
				</select>
			</label>
			{#if files.length > 1}
				<label class="field">
					{t('common.file')}
					<select bind:value={fileId}>
						{#each files as f (f.id)}
							<option value={String(f.id)}>{basename(f.path)}</option>
						{/each}
					</select>
				</label>
			{/if}
			<div><button class="btn" type="submit" disabled={busy}>{t('common.send')}</button></div>
		{/if}
		{#if result}
			<p class={['alert', { ok: result.ok }]} role={result.ok ? 'status' : 'alert'}>
				{result.text}
			</p>
		{/if}
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.75rem;
	}
</style>
