<script lang="ts">
	// Search the metadata providers by hand for one work, and apply a result.
	import { onMount } from 'svelte';
	import { applyCandidate, searchCandidates, type CandidateInfo } from '../api/metadata';
	import type { WorkDetail } from '../api/works';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import CandidateCard from './CandidateCard.svelte';

	interface Props {
		workId: number;
		/** What the form starts with: the title and the author the book has now. */
		title?: string;
		author?: string;
		/** Run the first search right away (the Inbox opens it on demand). */
		autoSearch?: boolean;
		/** Comics have no ISBN to search by (ADR 0029). */
		comic?: boolean;
		/** Called with the work after a candidate was applied. */
		onapplied: (work: WorkDetail) => void;
	}

	let {
		workId,
		title = '',
		author = '',
		autoSearch = false,
		comic = false,
		onapplied
	}: Props = $props();

	// The form starts from the book's values; the person edits it from there.
	// svelte-ignore state_referenced_locally
	let q = $state(title);
	// svelte-ignore state_referenced_locally
	let by = $state(author);
	let isbn = $state('');
	let results = $state<CandidateInfo[] | null>(null);
	let problems = $state<string[]>([]);
	let searching = $state(false);
	let applying = $state(false);
	let error = $state<string | null>(null);

	async function search(event?: SubmitEvent) {
		event?.preventDefault();
		searching = true;
		error = null;
		try {
			const found = await searchCandidates(workId, q, by, isbn);
			results = found.candidates;
			problems = found.errors;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			searching = false;
		}
	}

	async function use(candidate: CandidateInfo) {
		applying = true;
		error = null;
		try {
			onapplied(await applyCandidate(workId, candidate.provider, candidate.external_id));
		} catch (e) {
			error = errorMessage(e);
		} finally {
			applying = false;
		}
	}

	// Once: a search that fails must not run again by itself (searches are rate limited).
	onMount(() => {
		if (autoSearch) void search();
	});
</script>

<div class="search">
	<form onsubmit={search}>
		<label class="field">
			{t('common.title')}
			<input bind:value={q} maxlength="200" />
		</label>
		<label class="field">
			{t('common.author')}
			<input bind:value={by} maxlength="200" />
		</label>
		{#if !comic}
			<label class="field">
				{t('common.isbnOptional')}
				<input bind:value={isbn} maxlength="40" autocomplete="off" />
			</label>
		{/if}
		<button class="btn" type="submit" disabled={searching}>
			{searching ? t('common.searching') : t('common.search')}
		</button>
	</form>

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#each problems as problem (problem)}
		<p class="alert" role="alert">{problem}</p>
	{/each}

	{#if results !== null}
		{#if results.length === 0}
			<p class="muted">{t('web.metasearch.nothing')}</p>
		{:else}
			<div class="results">
				{#each results as candidate (`${candidate.provider}/${candidate.external_id}`)}
					<CandidateCard {candidate} busy={applying} onuse={use} />
				{/each}
			</div>
		{/if}
	{/if}
</div>

<style>
	.search {
		display: grid;
		gap: 0.75rem;
	}

	form {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
		align-items: end;
	}

	form .field {
		flex: 1 1 14rem;
	}

	.results {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 22rem), 1fr));
		gap: 0.75rem;
	}
</style>
