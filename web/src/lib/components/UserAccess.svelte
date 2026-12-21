<script lang="ts">
	// Admin: what one user may see (ADR 0014): all libraries or a checked few, and the highest
	// age rating. Takes effect on the user's next request. Admins always see everything.
	import { untrack } from 'svelte';
	import type { LibraryInfo, UserDetail } from '../api/admin';
	import { updateUser, userAccessOf, type UserAccess } from '../api/organise';
	import { errorMessage } from '../format';
	import {
		accessWarning,
		formOf,
		patchOf,
		sameForm,
		withMaxAge,
		type AccessForm
	} from '../organise/access';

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

	function toggleLibrary(libraryId: number, on: boolean) {
		form.libraryIds = on
			? [...form.libraryIds.filter((l) => l !== libraryId), libraryId]
			: form.libraryIds.filter((l) => l !== libraryId);
		done = false;
	}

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

<form onsubmit={save} aria-label="Access of {user.username}" data-testid="user-access">
	<fieldset>
		<legend>Libraries</legend>
		<label class="opt">
			<input
				type="radio"
				name="{id}-libs"
				value="all"
				checked={form.access === 'all'}
				onchange={() => ((form.access = 'all'), (done = false))}
			/>
			All libraries
		</label>
		<label class="opt">
			<input
				type="radio"
				name="{id}-libs"
				value="some"
				checked={form.access === 'some'}
				onchange={() => ((form.access = 'some'), (done = false))}
			/>
			Only these:
		</label>
		{#if form.access === 'some'}
			<ul class="libs">
				{#each libraries as lib (lib.id)}
					<li>
						<label class="opt">
							<input
								type="checkbox"
								checked={form.libraryIds.includes(lib.id)}
								onchange={(e) => toggleLibrary(lib.id, e.currentTarget.checked)}
							/>
							{lib.name}
						</label>
					</li>
				{/each}
				{#if libraries.length === 0}<li class="muted">There are no libraries yet.</li>{/if}
			</ul>
		{/if}
	</fieldset>

	<div class="grid">
		<label class="field">
			Highest age rating
			<select
				value={form.maxAge}
				onchange={(e) => ((form = withMaxAge(form, e.currentTarget.value)), (done = false))}
			>
				<option value="">No limit</option>
				{#each ageRatings as r (r)}
					<option value={r}>{r}</option>
				{/each}
			</select>
		</label>
		<label class="opt unrated">
			<input
				type="checkbox"
				bind:checked={form.allowUnrated}
				disabled={form.maxAge === ''}
				onchange={() => (done = false)}
			/>
			Allow books without an age rating
		</label>
	</div>

	{#if warning}<p class="alert warning">{warning}</p>{/if}
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if done}<p class="alert ok" role="status">Saved. It applies from their next request.</p>{/if}

	<div><button class="btn small" type="submit" disabled={busy || !dirty}>Save access</button></div>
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

	.libs {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: 0.25rem 1rem;
		margin: 0 0 0 1.5rem;
		padding: 0;
		list-style: none;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
		gap: 0.75rem;
		align-items: end;
	}

	.unrated {
		min-height: 2.4rem;
	}
</style>
