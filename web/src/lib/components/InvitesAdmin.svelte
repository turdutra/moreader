<script lang="ts">
	// Admin: one-time invite links (ADR 0021). A link is shown once, when it is made; the list
	// holds the open ones, which can be revoked.
	import { onMount } from 'svelte';
	import type { LibraryInfo } from '../api/admin';
	import {
		createInvite,
		INVITE_DAYS,
		inviteLink,
		listInvites,
		revokeInvite,
		type InviteInfo
	} from '../api/invites';
	import { errorMessage, formatTimestamp } from '../format';
	import { t } from '../i18n/index.svelte';
	import { accessSummary, accessWarning, patchOf, type AccessForm } from '../organise/access';
	import { copyText } from '../reader/clipboard';
	import AccessFields from './AccessFields.svelte';

	interface Props {
		libraries: LibraryInfo[];
		ageRatings: string[];
	}

	let { libraries, ageRatings }: Props = $props();

	const unlimited = (): AccessForm => ({
		access: 'all',
		libraryIds: [],
		maxAge: '',
		allowUnrated: true
	});

	let invites = $state<InviteInfo[]>([]);
	const openInvites = $derived(invites.filter((i) => i.status === 'open'));
	let error = $state<string | null>(null);

	let creating = $state(false); // the form is shown
	let days = $state(7);
	let form = $state<AccessForm>(unlimited());
	let busy = $state(false);
	/** The new link: shown until closed, then gone for good. */
	let link = $state<string | null>(null);
	let copied = $state<string | null>(null);
	const warning = $derived(accessWarning(form));

	const summary = (i: InviteInfo) =>
		accessSummary({ ...i, max_age_rating: i.max_age_rating ?? null }, libraries.length);

	async function load() {
		try {
			invites = await listInvites();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	onMount(() => void load());

	function start() {
		creating = true;
		link = null;
		copied = null;
		error = null;
		days = 7;
		form = unlimited();
	}

	async function create(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const made = await createInvite({ expires_in_days: days, ...patchOf($state.snapshot(form)) });
			link = inviteLink(location.origin, made.path);
			creating = false;
			await load();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	async function copy() {
		copied = (await copyText(link ?? '')) ? t('common.copied') : t('web.invites.copyFailed');
	}

	async function revoke(invite: InviteInfo) {
		error = null;
		try {
			await revokeInvite(invite.id);
		} catch (e) {
			error = errorMessage(e);
		}
		await load();
	}
</script>

<div class="invites" data-testid="invites">
	<h3>{t('web.invites.heading')}</h3>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}

	{#if link}
		<div class="panel">
			<label class="field">
				{t('web.invites.link')}
				<input readonly value={link} onfocus={(e) => e.currentTarget.select()} />
			</label>
			<p class="muted small">{t('web.invites.onlyOnce')}</p>
			<div class="row">
				<button class="btn small" type="button" onclick={copy}>{t('common.copy')}</button>
				<button class="btn secondary small" type="button" onclick={() => (link = null)}>
					{t('common.done')}
				</button>
				{#if copied}<span class="muted small" role="status">{copied}</span>{/if}
			</div>
		</div>
	{/if}

	{#if creating}
		<form class="panel" onsubmit={create} aria-label={t('web.invites.newLink')}>
			<label class="field">
				{t('web.invites.expiresAfter')}
				<select bind:value={days}>
					{#each INVITE_DAYS as d (d)}
						<option value={d}>{t('web.invites.days', { count: d })}</option>
					{/each}
				</select>
			</label>
			<details>
				<summary>{t('web.invites.limit')}</summary>
				<div class="fields">
					<AccessFields bind:form name="invite" {libraries} {ageRatings} />
				</div>
			</details>
			{#if warning}<p class="alert warning">{warning}</p>{/if}
			<div class="row">
				<button class="btn small" type="submit" disabled={busy}>
					{t('web.invites.createLink')}
				</button>
				<button class="btn secondary small" type="button" onclick={() => (creating = false)}>
					{t('common.cancel')}
				</button>
			</div>
		</form>
	{:else}
		<div>
			<button class="btn secondary small" type="button" onclick={start}>
				{t('web.invites.createInvite')}
			</button>
		</div>
	{/if}

	{#if openInvites.length > 0}
		<ul class="list" aria-label={t('web.invites.openInvites')}>
			{#each openInvites as invite (invite.id)}
				<li>
					<div>
						<div>{t('web.invites.expires', { when: formatTimestamp(invite.expires_at) })}</div>
						<div class="muted small">
							{t('web.invites.madeBy', { name: invite.created_by, summary: summary(invite) })}
						</div>
					</div>
					<button class="btn secondary small" type="button" onclick={() => revoke(invite)}>
						{t('web.invites.revoke')}<span class="visually-hidden">
							{t('web.invites.revokeHidden', { when: formatTimestamp(invite.expires_at) })}
						</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.invites {
		display: grid;
		gap: 0.75rem;
		margin-top: 0.75rem;
		border-top: 1px solid var(--border);
	}

	h3 {
		margin: 1.25rem 0 0;
		font-size: 1rem;
	}

	.panel {
		display: grid;
		gap: 0.75rem;
		padding: 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg);
	}

	.panel p {
		margin: 0;
	}

	.fields {
		display: grid;
		gap: 0.75rem;
		padding-top: 0.75rem;
	}

	summary {
		cursor: pointer;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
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
		padding: 0.5rem 0;
	}

	.list li + li {
		border-top: 1px solid var(--border);
	}

	.small {
		font-size: 0.85rem;
	}
</style>
