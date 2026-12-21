<script lang="ts">
	// Merge this book and another that is the same (admins), either way round.
	import { mergeWorks } from '../api/metadata';
	import { listWorks, type WorkDetail, type WorkSummary } from '../api/works';
	import { errorMessage, groupCredits, joinNames } from '../format';
	import Modal from './Modal.svelte';

	interface Props {
		work: WorkDetail;
		/** `into` is the book that remains (the other one, or this one). */
		onmerged: (into: number, note: string) => void;
		onclose: () => void;
	}

	let { work, onmerged, onclose }: Props = $props();

	let query = $state('');
	let results = $state<WorkSummary[] | null>(null);
	let target = $state<WorkSummary | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);

	async function run(action: () => Promise<void>) {
		busy = true;
		error = null;
		try {
			await action();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	function search(event: SubmitEvent) {
		event.preventDefault();
		target = null;
		void run(async () => {
			const page = await listWorks({ q: query, limit: 10, includeHidden: true });
			results = page.items.filter((w) => w.id !== work.id);
		});
	}

	function merge(into: 'other' | 'this') {
		const other = target;
		if (!other) return;
		void run(async () => {
			if (into === 'other') {
				await mergeWorks(other.id, [work.id]);
				onmerged(other.id, `“${work.title}” was merged into “${other.title}”.`);
			} else {
				await mergeWorks(work.id, [other.id]);
				onmerged(work.id, `“${other.title}” was merged into this book.`);
			}
			onclose();
		});
	}

	function byline(w: WorkSummary): string {
		const groups = groupCredits(w.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : w.authors);
	}
</script>

<Modal title="Merge into…" {onclose}>
	<p class="muted">
		Find the other copy of this book. The files of one move into the other, which keeps its title
		and details; the emptied book is deleted. This cannot be undone.
	</p>
	<form class="row" onsubmit={search}>
		<label class="field grow">
			<span>Search the library</span>
			<input bind:value={query} placeholder="Title or author" />
		</label>
		<button class="btn" type="submit" disabled={busy || query.trim() === ''}>Search</button>
	</form>
	{#if results !== null}
		{#if results.length === 0}
			<p class="muted">No other book matches.</p>
		{:else}
			<ul>
				{#each results as w (w.id)}
					<li>
						<label>
							<input type="radio" name="merge" value={w.id} onchange={() => (target = w)} />
							<strong>{w.title}</strong>
							<span class="muted">{byline(w)}</span>
						</label>
					</li>
				{/each}
			</ul>
		{/if}
	{/if}
	{#if target}
		<div class="row">
			<button class="btn danger" type="button" disabled={busy} onclick={() => merge('other')}>
				Merge this book into “{target.title}”
			</button>
			<button class="btn secondary" type="button" disabled={busy} onclick={() => merge('this')}>
				Merge “{target.title}” into this book
			</button>
		</div>
	{/if}
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
</Modal>

<style>
	p {
		margin: 0;
	}

	.row {
		align-items: end;
	}

	.grow {
		flex: 1 1 14rem;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}

	label {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.6rem;
		align-items: baseline;
		cursor: pointer;
	}
</style>
