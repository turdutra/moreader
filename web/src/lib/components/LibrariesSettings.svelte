<script lang="ts">
	// Settings: which of the libraries I may use I also want to see. Saved on the server, for all my
	// devices. Not access control: the books of an unticked library still open.
	import { onMount } from 'svelte';
	import { listLibrarySummaries, setHiddenLibraries, type LibrarySummary } from '../api/libraries';
	import { errorMessage } from '../format';

	let libraries = $state<LibrarySummary[] | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let saved = $state(false);

	onMount(async () => {
		try {
			libraries = await listLibrarySummaries();
		} catch (e) {
			error = errorMessage(e);
		}
	});

	async function toggle(id: number, shown: boolean) {
		if (!libraries) return;
		busy = true;
		error = null;
		saved = false;
		const wanted = libraries.filter((l) => (l.id === id ? !shown : l.hidden)).map((l) => l.id);
		try {
			const hidden = new Set(await setHiddenLibraries(wanted));
			libraries = libraries.map((l) => ({ ...l, hidden: hidden.has(l.id) }));
			saved = true;
		} catch (e) {
			error = errorMessage(e);
			// The box goes back to what the server has.
			libraries = [...libraries];
		} finally {
			busy = false;
		}
	}
</script>

<section class="card" aria-labelledby="my-libraries-h">
	<h2 id="my-libraries-h">Libraries</h2>
	<p class="muted">
		Untick a library to leave its books out of your library, series, search and feeds. The choice
		follows you to your other devices.
	</p>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if libraries === null}
		{#if !error}<p class="muted" role="status">Loading…</p>{/if}
	{:else if libraries.length === 0}
		<p class="muted">No library yet.</p>
	{:else}
		<ul>
			{#each libraries as library (library.id)}
				<li>
					<label>
						<input
							type="checkbox"
							checked={!library.hidden}
							disabled={busy}
							onchange={(e) => toggle(library.id, e.currentTarget.checked)}
						/>
						<span>{library.name}</span>
						<span class="muted">({library.work_count})</span>
					</label>
				</li>
			{/each}
		</ul>
		{#if saved}<p class="alert ok" role="status">Saved.</p>{/if}
	{/if}
</section>

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--space-2);
	}

	label {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}
</style>
