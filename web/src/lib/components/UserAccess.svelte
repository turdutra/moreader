<script lang="ts">
	// Admin: what one user may see (ADR 0014): all libraries or a checked few, and the highest
	// age rating; and whether they may identify books (ADR 0022). Takes effect on the user's next
	// request. Admins always see everything and may identify.
	import { untrack } from 'svelte';
	import type { LibraryInfo, UserDetail } from '../api/admin';
	import { updateUser, userAccessOf, type UserAccess } from '../api/organise';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { accessWarning, formOf, patchOf, sameForm, type AccessForm } from '../organise/access';
	import AccessFields from './AccessFields.svelte';

	interface Props {
		user: UserDetail;
		access: UserAccess;
		libraries: LibraryInfo[];
		ageRatings: string[];
		onsaved: (updated: UserDetail) => void;
	}

	let { user, access, libraries, ageRatings, onsaved }: Props = $props();

	let saved = $state<AccessForm>(untrack(() => formOf(access)));
	let form = $state<AccessForm>(untrack(() => formOf(access)));
	let busy = $state(false);
	let error = $state<string | null>(null);
	let done = $state(false);

	// Its own state: it is a permission (ADR 0022), not part of what the user may see.
	let savedIdentify = $state(untrack(() => user.can_identify));
	let canIdentify = $state(untrack(() => user.can_identify));
	const dirty = $derived(!sameForm($state.snapshot(form), saved) || canIdentify !== savedIdentify);
	const warning = $derived(accessWarning(form));
	const id = $derived(`access-${user.id}`);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		done = false;
		try {
			const updated = await updateUser(user.id, {
				...patchOf($state.snapshot(form)),
				can_identify: canIdentify
			});
			savedIdentify = canIdentify = updated.can_identify;
			const fresh = userAccessOf(updated);
			saved = formOf(fresh);
			form = formOf(fresh);
			done = true;
			onsaved(updated);
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<form
	onsubmit={save}
	aria-label={t('web.access.groupLabel', { name: user.username })}
	data-testid="user-access"
>
	<AccessFields bind:form name={id} {libraries} {ageRatings} onchange={() => (done = false)} />

	<fieldset>
		<legend>{t('web.access.permissions')}</legend>
		<label class="opt">
			<input type="checkbox" bind:checked={canIdentify} onchange={() => (done = false)} />
			{t('web.access.mayIdentify')}
		</label>
		<p class="muted hint">{t('web.access.mayIdentifyHelp')}</p>
	</fieldset>

	{#if warning}<p class="alert warning">{warning}</p>{/if}
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if done}<p class="alert ok" role="status">{t('web.access.savedNext')}</p>{/if}

	<div>
		<button class="btn small" type="submit" disabled={busy || !dirty}>
			{t('web.access.save')}
		</button>
	</div>
</form>

<style>
	form {
		display: grid;
		gap: 0.75rem;
		padding: 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg);
	}

	fieldset {
		display: grid;
		gap: 0.3rem;
		margin: 0;
		padding: 0;
		border: 0;
	}

	legend {
		padding: 0;
		margin-bottom: 0.25rem;
		color: var(--muted);
		font-size: var(--text-sm);
	}

	.opt {
		display: inline-flex;
		gap: 0.5rem;
		align-items: center;
	}

	.hint {
		margin: 0;
		font-size: var(--text-sm);
	}
</style>
