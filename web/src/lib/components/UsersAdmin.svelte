<script lang="ts">
	import { onMount } from 'svelte';
	import {
		createUser,
		deleteUser,
		listLibraries,
		listUsers,
		type LibraryInfo,
		type Role,
		type UserDetail
	} from '../api/admin';
	import { ageRatings, organisationSupported, userAccessOf } from '../api/organise';
	import { accessSummary, identifyNote } from '../organise/access';
	import InvitesAdmin from './InvitesAdmin.svelte';
	import UserAccess from './UserAccess.svelte';
	import UserSecurity from './UserSecurity.svelte';
	import { errorMessage, formatTimestamp } from '../format';
	import { t } from '../i18n/index.svelte';
	import { session } from '../session.svelte';

	let users = $state<UserDetail[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let username = $state('');
	let password = $state('');
	let role = $state<Role>('user');
	let creating = $state(false);
	let createError = $state<string | null>(null);

	let libraries = $state<LibraryInfo[]>([]);
	let accessOpen = $state<number | null>(null); // the user whose access panel is open
	// The open password reset or sign-out panel, one at a time.
	let security = $state<{ id: number; action: 'reset' | 'sign-out' } | null>(null);
	const organise = $derived(organisationSupported(session.info));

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

	onMount(() => {
		void load();
		// Only a server with access limits needs the library list (an older one has no such fields).
		if (organisationSupported(session.info)) {
			listLibraries().then(
				(list) => (libraries = list),
				() => {}
			);
		}
	});

	/** The access fields of a non-admin user, when the server has them. */
	function accessOf(user: UserDetail) {
		return organise && user.role !== 'admin' ? userAccessOf(user) : null;
	}

	function replaced(updated: UserDetail) {
		users = users.map((u) => (u.id === updated.id ? { ...u, ...updated } : u));
	}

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
	<h2 id="users-h">{t('common.users')}</h2>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else}
		<ul class="list">
			{#each users as user (user.id)}
				<li>
					<div class="what">
						<strong>{user.username}</strong>
						<span class="role {user.role}">
							{t(user.role === 'admin' ? 'web.users.adminRole' : 'web.users.userRole')}
						</span>
						{#if user.id === session.user?.id}<span class="muted">{t('web.users.you')}</span>{/if}
						<div class="muted small">
							{t('common.created', { when: formatTimestamp(user.created_at) })}
						</div>
						{#if accessOf(user)}
							<div class="muted small" data-testid="access-summary">
								{accessSummary(accessOf(user)!, libraries.length)}{identifyNote(user.can_identify)}
							</div>
						{/if}
					</div>
					<div class="actions">
						{#if accessOf(user)}
							<button
								class="btn secondary small"
								type="button"
								aria-expanded={accessOpen === user.id}
								aria-controls="access-panel-{user.id}"
								onclick={() => (accessOpen = accessOpen === user.id ? null : user.id)}
							>
								{t('web.users.access')}<span class="visually-hidden">
									{t('web.users.of', { name: user.username })}
								</span>
							</button>
						{/if}
						{#if user.id !== session.user?.id}
							<button
								class="btn secondary small"
								type="button"
								aria-expanded={security?.id === user.id && security.action === 'reset'}
								onclick={() => (security = { id: user.id, action: 'reset' })}
							>
								{t('web.users.resetPassword')}<span class="visually-hidden">
									{t('web.users.of', { name: user.username })}
								</span>
							</button>
							<button
								class="btn secondary small"
								type="button"
								aria-expanded={security?.id === user.id && security.action === 'sign-out'}
								onclick={() => (security = { id: user.id, action: 'sign-out' })}
							>
								{t('web.users.signOutAll')}<span class="visually-hidden">
									{t('web.users.of', { name: user.username })}
								</span>
							</button>
						{/if}
						{#if confirming === user.id}
							<div
								class="row"
								role="group"
								aria-label={t('web.users.confirmGroup', { name: user.username })}
							>
								<span>{t('web.users.confirmQuestion', { name: user.username })}</span>
								<button class="btn danger small" disabled={deleting} onclick={() => remove(user)}>
									{t('common.delete')}
								</button>
								<button class="btn secondary small" onclick={() => (confirming = null)}>
									{t('common.cancel')}
								</button>
							</div>
						{:else}
							<button
								class="btn secondary small"
								disabled={user.id === session.user?.id}
								title={user.id === session.user?.id ? t('web.users.notYourself') : undefined}
								onclick={() => (confirming = user.id)}
							>
								{t('common.delete')}<span class="visually-hidden"> {user.username}</span>
							</button>
						{/if}
					</div>
					{#if security?.id === user.id}
						<div class="access">
							<!-- A new panel per action: its fields and any shown password start empty. -->
							{#key security.action}
								<UserSecurity {user} action={security.action} onclose={() => (security = null)} />
							{/key}
						</div>
					{/if}
					{#if accessOf(user) && accessOpen === user.id}
						<div class="access" id="access-panel-{user.id}">
							<UserAccess
								{user}
								access={accessOf(user)!}
								{libraries}
								ageRatings={ageRatings(session.info)}
								onsaved={replaced}
							/>
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	<InvitesAdmin {libraries} ageRatings={ageRatings(session.info)} />

	<form onsubmit={create}>
		<h3>{t('web.users.addHeading')}</h3>
		<div class="fields">
			<label class="field">
				{t('common.username')}
				<input autocomplete="off" required bind:value={username} />
			</label>
			<label class="field">
				{t('common.password')}
				<input
					type="password"
					autocomplete="new-password"
					minlength="8"
					required
					bind:value={password}
				/>
			</label>
			<label class="field">
				{t('common.role')}
				<select bind:value={role}>
					<option value="user">{t('common.user')}</option>
					<option value="admin">{t('common.admin')}</option>
				</select>
			</label>
		</div>
		<div><button class="btn" type="submit" disabled={creating}>{t('common.addUser')}</button></div>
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

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
	}

	.access {
		flex-basis: 100%;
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
