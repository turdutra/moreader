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
	<h2 id="apps-h">Apps and devices</h2>
	<p class="muted">
		KOReader, Moon+ Reader and other reading apps cannot sign in like the website. Give each one its
		own <strong>app password</strong>: it only works for those apps (not for your account), and you
		can revoke it here at any time.
	</p>

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">Loading…</p>
	{:else if passwords.length === 0}
		<p class="muted">No app passwords yet.</p>
	{:else}
		<ul class="list">
			{#each passwords as password (password.id)}
				<li>
					<div class="what">
						<strong>{password.name}</strong>
						<span class="badge">{PURPOSE_LABELS[password.purpose]}</span>
						<div class="muted small">
							Created {formatTimestamp(password.created_at)} · last used
							{formatTimestamp(password.last_used, 'never')}
						</div>
					</div>
					<button
						class="btn secondary small"
						disabled={removing === password.id}
						onclick={() => revoke(password)}
					>
						Revoke<span class="visually-hidden"> {password.name}</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}

	{#if fresh}
		<div class="fresh" role="status">
			<p>
				<strong>Password for “{fresh.name}”.</strong> Copy it now: it is shown only once.
			</p>
			<dl>
				<dt>Username</dt>
				<dd><code>{fresh.username}</code></dd>
				<dt>Password</dt>
				<dd><code class="secret">{fresh.secret}</code></dd>
			</dl>
			<div class="row">
				<button class="btn secondary small" type="button" onclick={() => copy(fresh!.secret)}>
					{copied ? 'Copied' : 'Copy password'}
				</button>
				<button class="btn secondary small" type="button" onclick={() => (fresh = null)}>
					Done, hide it
				</button>
			</div>
		</div>
	{/if}

	<form onsubmit={create}>
		<h3>New app password</h3>
		<div class="fields">
			<label class="field">
				Name
				<input
					placeholder="Kobo, Moon+ Reader…"
					maxlength="100"
					autocomplete="off"
					required
					bind:value={name}
				/>
			</label>
			<label class="field">
				Works for
				<select bind:value={purpose}>
					{#each Object.entries(PURPOSE_LABELS) as [value, label] (value)}
						<option {value}>{label}</option>
					{/each}
				</select>
			</label>
		</div>
		<div><button class="btn" type="submit" disabled={creating}>Create app password</button></div>
		{#if createError}<p class="alert" role="alert">{createError}</p>{/if}
	</form>

	<h3>How to use it</h3>
	<p>
		<strong>KOReader, sync progress</strong>: open
		<em>Tools → Progress sync → Custom sync server</em>
		and enter <code>{urls.kosync}</code>. Then <em>Register / Login</em> with your username{session.user
			? ` (${session.user.username})`
			: ''} and the app password, and press
		<em>Login</em>. (Do not press Register: moreader makes no accounts there.) Use
		<em>Settings → Document matching method → Binary</em> (the default) and turn on automatic sync if
		you like.
	</p>
	<p>
		<strong>KOReader, browse the library</strong>: in the file browser open
		<em>Search → OPDS catalog</em>, add a catalog with the address <code>{urls.opds}</code>, your
		username and an app password.
	</p>
	<p>
		<strong>Moon+ Reader and other OPDS apps</strong>: add a custom OPDS catalogue with the address
		<code>{urls.opds}</code>
		and sign in with the username and app password (HTTP Basic). Your account password does not work there.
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
