<script lang="ts">
	import { onMount } from 'svelte';
	import { getServerInfo, type ServerInfo } from '../lib/api/info';

	let info = $state<ServerInfo | null>(null);
	let failure = $state<string | null>(null);

	onMount(async () => {
		try {
			info = await getServerInfo();
		} catch (e) {
			failure = e instanceof Error ? e.message : String(e);
		}
	});
</script>

<svelte:head>
	<title>moreader</title>
</svelte:head>

<section class="card">
	<h1>Server</h1>
	{#if info}
		<p data-testid="server-info">{info.name} <span class="muted">v{info.version}</span></p>
	{:else if failure}
		<p class="error" role="alert">Cannot reach the server: {failure}</p>
	{:else}
		<p class="muted">Connecting…</p>
	{/if}
</section>

<section class="card">
	<h2>Library</h2>
	<p class="muted">Library coming soon.</p>
</section>

<style>
	.card {
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		padding: 1rem 1.25rem;
		margin-bottom: 1rem;
	}

	h1,
	h2 {
		margin: 0 0 0.5rem;
		font-size: 1.1rem;
	}

	p {
		margin: 0;
	}

	.muted {
		color: var(--muted);
	}

	.error {
		color: var(--danger);
	}
</style>
