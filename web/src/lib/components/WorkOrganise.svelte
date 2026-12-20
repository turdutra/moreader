<script lang="ts">
	// On the work page: hide or unhide the book, put it in a folder, and see which of my folders
	// hold it (ADR 0014).
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { hideWorks, organisationOf, unhideWork, type FolderRef } from '../api/organise';
	import type { WorkDetail } from '../api/works';
	import { errorMessage } from '../format';
	import { hideLabel } from '../organise/hidden';
	import AddToFolderDialog from './AddToFolderDialog.svelte';

	let { work }: { work: WorkDetail } = $props();

	const initial = untrack(() => organisationOf(work));
	let hidden = $state(initial.hidden);
	let inFolders = $state<FolderRef[]>(initial.collections);
	let adding = $state(false);
	let busy = $state(false);
	let note = $state<string | null>(null);
	let error = $state<string | null>(null);

	// A reload of the work (an edit, a match) brings fresh values.
	$effect(() => {
		const fresh = organisationOf(work);
		untrack(() => {
			hidden = fresh.hidden;
			inFolders = fresh.collections;
		});
	});

	async function toggleHidden() {
		busy = true;
		error = null;
		note = null;
		try {
			if (hidden) await unhideWork(work.id);
			else await hideWorks([work.id]);
			hidden = !hidden;
			note = hidden
				? 'Hidden from your library. Show hidden books in the library filters to find it again.'
				: 'Back in your library.';
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	function added(message: string, folder: { id: number; name: string }) {
		note = message;
		error = null;
		if (!inFolders.some((f) => f.id === folder.id))
			inFolders = [...inFolders, { id: folder.id, name: folder.name }];
	}
</script>

<section class="organise" aria-label="My organisation of this book" data-testid="work-organise">
	<div class="row">
		<button class="btn secondary small" type="button" onclick={() => (adding = true)}>
			Add to folder…
		</button>
		<button class="btn secondary small" type="button" disabled={busy} onclick={toggleHidden}>
			{hideLabel(hidden)}
		</button>
		{#if hidden}<span class="badge" data-testid="hidden-badge">Hidden</span>{/if}
	</div>
	{#if inFolders.length > 0}
		<p class="folders">
			<span class="muted">In my folders:</span>
			{#each inFolders as f, i (f.id)}
				<a href={resolve('/folders/[id]', { id: String(f.id) })}>{f.name}</a>{i <
				inFolders.length - 1
					? ', '
					: ''}
			{/each}
		</p>
	{/if}
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}
</section>

{#if adding}
	<AddToFolderDialog
		workIds={[work.id]}
		what="“{work.title}”"
		containing={inFolders.map((f) => f.id)}
		onclose={() => (adding = false)}
		ondone={added}
	/>
{/if}

<style>
	.organise {
		display: grid;
		gap: 0.6rem;
		margin: 1rem 0;
	}

	.folders {
		margin: 0;
	}

	.badge {
		padding: 0 0.5rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		color: var(--muted);
		font-size: 0.72rem;
		font-weight: 600;
		text-transform: uppercase;
	}
</style>
