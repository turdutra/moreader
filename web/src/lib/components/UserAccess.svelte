<script lang="ts">
	// Admin: what one user may see (ADR 0014): all libraries or a checked few, and the highest
	// age rating. Takes effect on the user's next request. Admins always see everything.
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

	const dirty = $derived(!sameForm($state.snapshot(form), saved));
	const warning = $derived(accessWarning(form));
	const id = $derived(`access-${user.id}`);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		done = false;
		try {
			const updated = await updateUser(user.id, patchOf($state.snapshot(form)));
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
</style>
