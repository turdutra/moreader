<script lang="ts">
	import { onMount } from 'svelte';
	import { createUser, deleteUser, listUsers, type Role, type UserDetail } from '../api/admin';
	import { errorMessage, formatTimestamp } from '../format';
	import { session } from '../session.svelte';

	let users = $state<UserDetail[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let username = $state('');
	let password = $state('');
	let role = $state<Role>('user');
	let creating = $state(false);
	let createError = $state<string | null>(null);

	let confirming = $state<number | null>(null); // the user whose deletion waits for a click
	let deleting = $state(false);

	async function load() {
		try {
			users = await listUsers();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loading = false;
		}
	}

	onMount(load);

	async function create(event: SubmitEvent) {
		event.preventDefault();
		creating = true;
		createError = null;
		try {
			await createUser({ username: username.trim(), password, role });
			username = password = '';
			role = 'user';
			await load();
		} catch (e) {
			createError = errorMessage(e);
		} finally {
			creating = false;
		}
	}

	async function remove(user: UserDetail) {
		deleting = true;
		error = null;
		try {
			await deleteUser(user.id);
			confirming = null;
			await load();
		} catch (e) {
			error = errorMessage(e);
			confirming = null;
		} finally {
			deleting = false;
		}
	}
</script>

<section class="card" aria-labelledby="users-h">
	<h2 id="users-h">Users</h2>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">Loading…</p>
	{:else}
		<ul class="list">
			{#each users as user (user.id)}
				<li>
					<div class="what">
						<strong>{user.username}</strong>
						<span class="role {user.role}">{user.role}</span>
						{#if user.id === session.user?.id}<span class="muted">(you)</span>{/if}
						<div class="muted small">Created {formatTimestamp(user.created_at)}</div>
					</div>
					{#if confirming === user.id}
						<div class="row" role="group" aria-label="Confirm deleting {user.username}">
							<span>Delete {user.username} and their sessions?</span>
							<button class="btn danger small" disabled={deleting} onclick={() => remove(user)}>
								Delete
							</button>
							<button class="btn secondary small" onclick={() => (confirming = null)}>
								Cancel
							</button>
						</div>
					{:else}
						<button
							class="btn secondary small"
							disabled={user.id === session.user?.id}
							title={user.id === session.user?.id ? 'You cannot delete yourself' : undefined}
							onclick={() => (confirming = user.id)}
						>
							Delete<span class="visually-hidden"> {user.username}</span>
						</button>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	<form onsubmit={create}>
		<h3>Add a user</h3>
		<div class="fields">
			<label class="field">
				Username
				<input autocomplete="off" required bind:value={username} />
			</label>
			<label class="field">
				Password
				<input
					type="password"
					autocomplete="new-password"
					minlength="8"
					required
					bind:value={password}
				/>
			</label>
			<label class="field">
				Role
				<select bind:value={role}>
					<option value="user">User</option>
					<option value="admin">Admin</option>
				</select>
			</label>
		</div>
		<div><button class="btn" type="submit" disabled={creating}>Add user</button></div>
		{#if createError}<p class="alert" role="alert">{createError}</p>{/if}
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
	}

	.role {
		margin-left: 0.4rem;
		padding: 0 0.5rem;
		border: 1px solid var(--border);
		border-radius: 999px;
		color: var(--muted);
		font-size: 0.72rem;
		font-weight: 600;
		text-transform: uppercase;
	}

	.role.admin {
		color: var(--accent);
		border-color: var(--accent);
	}

	form {
		display: grid;
		gap: 0.75rem;
		border-top: 1px solid var(--border);
		margin-top: 0.75rem;
	}

	.fields {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
		gap: 0.75rem;
	}
</style>
