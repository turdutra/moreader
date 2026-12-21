<script lang="ts">
	import { onMount } from 'svelte';
	import {
		PURPOSE_LABELS,
		appUrls,
		createAppPassword,
		deleteAppPassword,
		listAppPasswords,
		type AppPasswordInfo,
		type AppPurpose,
		type CreatedAppPassword
	} from '../api/appPasswords';
	import { errorMessage, formatTimestamp } from '../format';
	import { t } from '../i18n/index.svelte';
	import { session } from '../session.svelte';

	let passwords = $state<AppPasswordInfo[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let name = $state('');
	let purpose = $state<AppPurpose>('any');
	let creating = $state(false);
	let createError = $state<string | null>(null);
	/** The password just made: its secret is shown here once and then forgotten. */
	let fresh = $state<CreatedAppPassword | null>(null);
	let copied = $state(false);

	let removing = $state<number | null>(null);

	// Shown in the help text; empty while rendering on the server (static build).
	const urls = $derived(appUrls(typeof location === 'undefined' ? '' : location.origin));

	async function load() {
		try {
			passwords = await listAppPasswords();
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
		copied = false;
		try {
			fresh = await createAppPassword({ name: name.trim(), purpose });
			name = '';
			await load();
		} catch (e) {
			createError = errorMessage(e);
		} finally {
			creating = false;
		}
	}

	async function copy(text: string) {
		try {
			await navigator.clipboard.writeText(text);
			copied = true;
		} catch {
			copied = false; // the secret is selectable text: copy it by hand
		}
	}

	async function revoke(password: AppPasswordInfo) {
		removing = password.id;
		error = null;
		try {
			await deleteAppPassword(password.id);
			if (fresh?.id === password.id) fresh = null;
			await load();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			removing = null;
		}
	}
</script>

<section class="card" aria-labelledby="apps-h">
	<h2 id="apps-h">{t('web.apps.heading')}</h2>
	<p class="muted">
		{t('web.apps.intro1')} <strong>{t('common.appPassword')}</strong>{t('web.apps.intro2')}
	</p>

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if passwords.length === 0}
		<p class="muted">{t('web.apps.none')}</p>
	{:else}
		<ul class="list">
			{#each passwords as password (password.id)}
				<li>
					<div class="what">
						<strong>{password.name}</strong>
						<span class="badge">{t(PURPOSE_LABELS[password.purpose])}</span>
						<div class="muted small">
							{t('web.apps.created', {
								when: formatTimestamp(password.created_at),
								used: formatTimestamp(password.last_used)
							})}
						</div>
					</div>
					<button
						class="btn secondary small"
						disabled={removing === password.id}
						onclick={() => revoke(password)}
					>
						{t('web.apps.revoke')}<span class="visually-hidden"> {password.name}</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}

	{#if fresh}
		<div class="fresh" role="status">
			<p>
				<strong>{t('web.apps.fresh', { name: fresh.name })}</strong>
				{t('web.apps.copyNow')}
			</p>
			<dl>
				<dt>{t('common.username')}</dt>
				<dd><code>{fresh.username}</code></dd>
				<dt>{t('common.password')}</dt>
				<dd><code class="secret">{fresh.secret}</code></dd>
			</dl>
			<div class="row">
				<button class="btn secondary small" type="button" onclick={() => copy(fresh!.secret)}>
					{copied ? t('web.security.copiedShort') : t('web.security.copyPassword')}
				</button>
				<button class="btn secondary small" type="button" onclick={() => (fresh = null)}>
					{t('web.apps.doneHide')}
				</button>
			</div>
		</div>
	{/if}

	<form onsubmit={create}>
		<h3>{t('web.apps.newHeading')}</h3>
		<div class="fields">
			<label class="field">
				{t('common.name')}
				<input
					placeholder={t('web.apps.namePlaceholder')}
					maxlength="100"
					autocomplete="off"
					required
					bind:value={name}
				/>
			</label>
			<label class="field">
				{t('web.apps.worksFor')}
				<select bind:value={purpose}>
					{#each Object.entries(PURPOSE_LABELS) as [value, label] (value)}
						<option {value}>{t(label)}</option>
					{/each}
				</select>
			</label>
		</div>
		<div><button class="btn" type="submit" disabled={creating}>{t('web.apps.create')}</button></div>
		{#if createError}<p class="alert" role="alert">{createError}</p>{/if}
	</form>

	<h3>{t('web.apps.howTo')}</h3>
	<!-- The names in <em> are KOReader's own menus: they stay as KOReader writes them. -->
	<p>
		<strong>{t('web.apps.koSync')}</strong>{t('web.apps.koSyncOpen')}
		<!-- i18n-ignore -->
		<em>Tools → Progress sync → Custom sync server</em>
		{t('web.apps.koSyncEnter')} <code>{urls.kosync}</code>{t('web.apps.koSyncThen')}
		<!-- i18n-ignore -->
		<em>Register / Login</em>
		{t('web.apps.koSyncUser', { user: session.user ? ` (${session.user.username})` : '' })}
		<!-- i18n-ignore -->
		<em>Login</em>{t('web.apps.koSyncNoRegister')}
		<!-- i18n-ignore -->
		<em>Settings → Document matching method → Binary</em>
		{t('web.apps.koSyncEnd')}
	</p>
	<p>
		<strong>{t('web.apps.koBrowse')}</strong>{t('web.apps.koBrowseOpen')}
		<!-- i18n-ignore -->
		<em>Search → OPDS catalog</em>{t('web.apps.koBrowseAdd')} <code>{urls.opds}</code>{t(
			'web.apps.koBrowseEnd'
		)}
	</p>
	<p>
		<strong>{t('web.apps.moon')}</strong>{t('web.apps.moonAdd')}
		<code>{urls.opds}</code>
		{t('web.apps.moonEnd')}
	</p>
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

	.badge {
		margin-left: 0.4rem;
		padding: 0 0.5rem;
		border: 1px solid var(--border);
		border-radius: 999px;
		color: var(--muted);
		font-size: 0.72rem;
		font-weight: 600;
	}

	.fresh {
		margin: 1rem 0;
		padding: 0.75rem 1rem;
		border: 1px solid var(--ok);
		border-radius: 0.5rem;
	}

	.fresh dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.25rem 1rem;
		margin: 0.5rem 0;
	}

	.fresh dd {
		margin: 0;
	}

	.secret {
		font-size: 1.15rem;
		letter-spacing: 0.08em;
		user-select: all;
		overflow-wrap: anywhere;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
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

	code {
		overflow-wrap: anywhere;
	}
</style>
