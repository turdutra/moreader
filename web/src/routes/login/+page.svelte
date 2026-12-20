<script lang="ts">
	import { login } from '../../lib/api/auth';

	let username = $state('');
	let password = $state('');
	let message = $state<string | null>(null);
	let busy = $state(false);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		try {
			const result = await login({ username, password });
			message = result.message ?? (result.ok ? 'Logged in.' : 'Login failed.');
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head>
	<title>Log in · moreader</title>
</svelte:head>

<form class="card" onsubmit={submit}>
	<h1>Log in</h1>
	<label>
		Username
		<input name="username" autocomplete="username" required bind:value={username} />
	</label>
	<label>
		Password
		<input
			name="password"
			type="password"
			autocomplete="current-password"
			required
			bind:value={password}
		/>
	</label>
	<button type="submit" disabled={busy}>Log in</button>
	{#if message}
		<p class="note" role="status">{message}</p>
	{/if}
</form>

<style>
	.card {
		display: grid;
		gap: 0.9rem;
		max-width: 24rem;
		margin: 2rem auto;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		padding: 1.25rem;
	}

	h1 {
		margin: 0;
		font-size: 1.25rem;
	}

	label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.9rem;
		color: var(--muted);
	}

	input {
		padding: 0.55rem 0.7rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--bg);
		color: var(--text);
	}

	input:focus-visible,
	button:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	button {
		padding: 0.6rem 1rem;
		border: 0;
		border-radius: 8px;
		background: var(--accent);
		color: var(--accent-text);
		font-weight: 600;
		cursor: pointer;
	}

	button:disabled {
		opacity: 0.6;
		cursor: default;
	}

	.note {
		margin: 0;
		color: var(--muted);
		font-size: 0.9rem;
	}
</style>
