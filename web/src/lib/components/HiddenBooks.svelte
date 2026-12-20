<script lang="ts">
	// Settings: the books I hid (ADR 0014), with a way to unhide each. Hiding is only a way of
	// tidying my own library; it never touches the files or other users.
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { listHiddenWorks, unhideWork, type OrganisedWork } from '../api/organise';
	import { errorMessage, groupCredits, joinNames } from '../format';

	const PAGE_SIZE = 50;

	let works = $state<OrganisedWork[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let busy = $state<number | null>(null);

	async function load(offset: number) {
		try {
			const page = await listHiddenWorks({ limit: PAGE_SIZE, offset });
			works = offset === 0 ? page.items : [...works, ...page.items];
			total = page.total;
			error = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loading = false;
			loadingMore = false;
		}
	}

	onMount(() => void load(0));

	async function unhide(work: OrganisedWork) {
		busy = work.id;
		error = null;
		try {
			await unhideWork(work.id);
			works = works.filter((w) => w.id !== work.id);
			total = Math.max(0, total - 1);
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = null;
		}
	}

	function credit(work: OrganisedWork): string {
		const groups = groupCredits(work.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : work.authors);
	}
</script>

<section class="card" aria-labelledby="hidden-h" data-testid="hidden-books">
	<h2 id="hidden-h">Hidden books</h2>
	<p class="muted">
		Books you hid from your library. Nobody else is affected and no file is touched. To see them in
		the library, turn on “Show hidden” there.
	</p>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">Loading…</p>
	{:else if works.length === 0}
		<p class="muted">You have not hidden any book.</p>
	{:else}
		<ul class="list">
			{#each works as work (work.id)}
				<li>
					<div class="what">
						<a href={resolve('/works/[id]', { id: String(work.id) })}>{work.title}</a>
						{#if credit(work)}<span class="muted small"> · {credit(work)}</span>{/if}
					</div>
					<button
						class="btn secondary small"
						type="button"
						disabled={busy === work.id}
						onclick={() => unhide(work)}
					>
						Unhide<span class="visually-hidden"> {work.title}</span>
					</button>
				</li>
			{/each}
		</ul>
		{#if works.length < total}
			<button
				class="btn secondary small"
				type="button"
				disabled={loadingMore}
				onclick={() => {
					loadingMore = true;
					void load(works.length);
				}}
			>
				Show more ({total - works.length} left)
			</button>
		{/if}
	{/if}
</section>

<style>
	.list {
		list-style: none;
		margin: 0 0 0.75rem;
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

	.what {
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.small {
		font-size: 0.85rem;
	}
</style>
