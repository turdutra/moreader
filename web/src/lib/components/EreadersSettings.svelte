<script lang="ts">
	// Settings: the e-reader addresses books can be mailed to (ADR 0014). A book can only be sent
	// to one of these, never to an address typed at the moment of sending.
	import { onMount } from 'svelte';
	import { createEreader, deleteEreader, listEreaders, type Ereader } from '../api/organise';
	import { errorMessage } from '../format';

	let ereaders = $state<Ereader[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let name = $state('');
	let email = $state('');
	let saving = $state(false);
	let formError = $state<string | null>(null);
	let removing = $state<number | null>(null);
	let confirming = $state<number | null>(null);

	async function load() {
		try {
			ereaders = await listEreaders();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loading = false;
		}
	}

	onMount(load);

	async function add(event: SubmitEvent) {
		event.preventDefault();
		saving = true;
		formError = null;
		try {
			await createEreader({ name: name.trim(), email: email.trim() });
			name = email = '';
			await load();
		} catch (e) {
			formError = errorMessage(e);
		} finally {
			saving = false;
		}
	}

	async function remove(ereader: Ereader) {
		removing = ereader.id;
		error = null;
		try {
			await deleteEreader(ereader.id);
			confirming = null;
			await load();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			removing = null;
		}
	}
</script>

<section class="card" aria-labelledby="ereaders-h" data-testid="ereaders">
	<h2 id="ereaders-h">E-readers</h2>
	<p class="muted">
		Send a book to your Kindle or another e-reader by e-mail. Add its address here (for a Kindle:
		its “Send to Kindle” address, and allow this server’s sender in your Amazon account).
	</p>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">Loading…</p>
	{:else if ereaders.length === 0}
		<p class="muted">No e-reader yet.</p>
	{:else}
		<ul class="list">
			{#each ereaders as e (e.id)}
				<li>
					<div>
						<strong>{e.name}</strong>
						<div class="muted small">{e.email}</div>
					</div>
					{#if confirming === e.id}
						<div class="row" role="group" aria-label="Confirm removing {e.name}">
							<span>Remove {e.name}?</span>
							<button
								class="btn danger small"
								type="button"
								disabled={removing === e.id}
								onclick={() => remove(e)}
							>
								Remove
							</button>
							<button class="btn secondary small" type="button" onclick={() => (confirming = null)}>
								Cancel
							</button>
						</div>
					{:else}
						<button class="btn secondary small" type="button" onclick={() => (confirming = e.id)}>
							Remove<span class="visually-hidden"> {e.name}</span>
						</button>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	<form onsubmit={add}>
		<h3>Add an e-reader</h3>
		<div class="fields">
			<label class="field">
				Name
				<input bind:value={name} maxlength="100" required placeholder="Kindle" autocomplete="off" />
			</label>
			<label class="field">
				E-mail address
				<input
					type="email"
					bind:value={email}
					maxlength="254"
					required
					placeholder="name_abc123@kindle.com"
					autocomplete="off"
				/>
			</label>
		</div>
		<div><button class="btn" type="submit" disabled={saving}>Add e-reader</button></div>
		{#if formError}<p class="alert" role="alert">{formError}</p>{/if}
	</form>
</section>

<style>
	h3 {
		margin: 1.25rem 0 0.5rem;
		font-size: 1rem;
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.list li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		align-items: center;
		justify-content: space-between;
		padding: 0.6rem 0;
	}

	.list li + li {
		border-top: 1px solid var(--border);
	}

	.small {
		font-size: 0.85rem;
		overflow-wrap: anywhere;
	}

	form {
		display: grid;
		gap: 0.75rem;
		border-top: 1px solid var(--border);
		margin-top: 0.75rem;
	}

	.fields {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
		gap: 0.75rem;
	}
</style>
