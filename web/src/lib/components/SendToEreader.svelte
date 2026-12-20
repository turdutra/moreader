<script lang="ts">
	// "Send to e-reader": mail a file of this book to one of my saved addresses (ADR 0014). Only
	// shown when the server can send mail. Says what happened, including "too many today" (429).
	import { resolve } from '$app/paths';
	import { ApiError } from '../api/client';
	import { listEreaders, sendFileToEreader, type Ereader } from '../api/organise';
	import { basename, errorMessage } from '../format';
	import type { FileInfo } from '../api/works';
	import { sendFailureMessage } from '../organise/send';

	let { files }: { files: FileInfo[] } = $props();

	const sendable = $derived(files.filter((f) => !f.missing));

	let open = $state(false);
	let ereaders = $state<Ereader[] | null>(null);
	let loadError = $state<string | null>(null);
	let ereaderId = $state('');
	let fileId = $state('');
	let busy = $state(false);
	let result = $state<{ ok: boolean; text: string } | null>(null);

	async function toggle() {
		open = !open;
		result = null;
		if (open && ereaders === null) {
			try {
				ereaders = await listEreaders();
				ereaderId = ereaders[0] ? String(ereaders[0].id) : '';
				loadError = null;
			} catch (e) {
				loadError = errorMessage(e);
			}
		}
		if (open && fileId === '' && sendable[0]) fileId = String(sendable[0].id);
	}

	async function send(event: SubmitEvent) {
		event.preventDefault();
		if (busy || ereaderId === '' || fileId === '') return;
		busy = true;
		result = null;
		try {
			const name = await sendFileToEreader(Number(fileId), Number(ereaderId));
			result = {
				ok: true,
				text: `Sent to ${name || 'your e-reader'}. It can take a few minutes to arrive.`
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

{#if sendable.length > 0}
	<div class="send">
		<button
			class="btn secondary small"
			type="button"
			aria-expanded={open}
			onclick={toggle}
			data-testid="send-to-ereader"
		>
			Send to e-reader
		</button>
		{#if open}
			<form onsubmit={send}>
				{#if loadError}
					<p class="alert" role="alert">{loadError}</p>
				{:else if ereaders === null}
					<p class="muted" role="status">Loading…</p>
				{:else if ereaders.length === 0}
					<p class="muted">
						You have not added an e-reader yet. Add its address in
						<a href={resolve('/settings')}>Settings</a>.
					</p>
				{:else}
					<label class="field">
						Send to
						<select bind:value={ereaderId}>
							{#each ereaders as e (e.id)}
								<option value={String(e.id)}>{e.name} ({e.email})</option>
							{/each}
						</select>
					</label>
					{#if sendable.length > 1}
						<label class="field">
							File
							<select bind:value={fileId}>
								{#each sendable as f (f.id)}
									<option value={String(f.id)}>{basename(f.path)}</option>
								{/each}
							</select>
						</label>
					{/if}
					<div><button class="btn small" type="submit" disabled={busy}>Send</button></div>
				{/if}
				{#if result}
					<p class={['alert', { ok: result.ok }]} role={result.ok ? 'status' : 'alert'}>
						{result.text}
					</p>
				{/if}
			</form>
		{/if}
	</div>
{/if}

<style>
	.send {
		display: grid;
		gap: 0.6rem;
		justify-items: start;
	}

	form {
		display: grid;
		gap: 0.6rem;
		width: min(100%, 26rem);
	}
</style>
