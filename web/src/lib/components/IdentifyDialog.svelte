<script lang="ts">
	// Identify a book by hand (ADR 0022): the stored candidates side by side, a search of the
	// providers, and "No match". Nothing is written to the book files. Running the automatic match
	// again ("Try again") is for admins.
	import { onMount } from 'svelte';
	import {
		applyCandidate,
		getWorkMatch,
		markNoMatch,
		matchWork,
		type CandidateInfo,
		type WorkMatchInfo
	} from '../api/metadata';
	import type { WorkDetail } from '../api/works';
	import { errorMessage, groupCredits, joinNames, joinText, basename } from '../format';
	import { t } from '../i18n/index.svelte';
	import { MATCH_STATE_LABELS, matchResultText } from '../metadata';
	import { kindLabel } from '../reader/route';
	import CandidateCard from './CandidateCard.svelte';
	import MetadataSearch from './MetadataSearch.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		work: WorkDetail;
		admin: boolean;
		/** The work changed on the server; `note` says what happened. */
		onchanged: (note: string) => void;
		onclose: () => void;
	}

	let { work, admin, onchanged, onclose }: Props = $props();

	let info = $state<WorkMatchInfo | null>(null);
	let busy = $state(false);
	let searching = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);

	const author = $derived(joinNames(groupCredits(work.authors).authors));
	// A comic is identified as its series: the answer goes to every volume (ADR 0029).
	const comic = $derived(work.items.some((i) => i.kind === 'comic'));
	const seriesName = $derived(comic ? work.series?.name : undefined);

	async function load() {
		try {
			info = await getWorkMatch(work.id);
			searching = searching || info.candidates.length === 0;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	onMount(load);

	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		error = null;
		note = null;
		try {
			await action();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	function done(message: string) {
		onchanged(message);
		onclose();
	}

	function apply(candidate: CandidateInfo) {
		void run(async () => {
			await applyCandidate(work.id, candidate.provider, candidate.external_id);
			done(t('web.identify.applied'));
		});
	}

	function noMatch() {
		void run(async () => {
			await markNoMatch(work.id);
			done(t('web.identify.markedNoMatch'));
		});
	}

	function again() {
		void run(async () => {
			const r = await matchWork(work.id);
			if (r.result === 'applied') {
				done(matchResultText(r.result, r.message));
				return;
			}
			note = matchResultText(r.result, r.message);
			onchanged(note);
			await load();
		});
	}
</script>

<Modal title={t('web.identify.title', { title: seriesName ?? work.title })} wide {onclose}>
	{#if seriesName !== undefined}
		<p>{t('common.identifySeriesNote')}</p>
	{/if}
	{#if info}
		<p class="muted">{t(MATCH_STATE_LABELS[info.state ?? 'unmatched'])}</p>
		<ul class="where muted">
			{#each info.items as item (item.id)}
				<li>
					<strong>{kindLabel(item.kind)}</strong>
					<code>{item.library}: {item.path}</code>
					{#if item.files_count > 1}
						<span>
							{t('web.identify.filesExample', {
								count: item.files_count,
								examples: joinText(item.files.map(basename).slice(0, 2))
							})}
						</span>
					{/if}
				</li>
			{/each}
		</ul>

		{#if info.candidates.length > 0}
			<h3>{t('web.identify.candidates')}</h3>
			<div class="candidates">
				{#each info.candidates as candidate (`${candidate.provider}/${candidate.external_id}`)}
					<CandidateCard {candidate} {busy} onuse={apply} />
				{/each}
			</div>
		{:else}
			<p class="muted">{t('web.identify.none')}</p>
		{/if}
	{:else if !error}
		<p class="muted" role="status">{t('common.loading')}</p>
	{/if}

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}

	<div class="row">
		{#if !searching}
			<button class="btn secondary small" type="button" onclick={() => (searching = true)}>
				{t('web.identify.byHand')}
			</button>
		{/if}
		{#if admin}
			<button class="btn secondary small" type="button" disabled={busy} onclick={again}>
				{t('common.retry')}
			</button>
		{/if}
		<button class="btn secondary small" type="button" disabled={busy} onclick={noMatch}>
			{t('common.noMatch')}
		</button>
	</div>

	{#if info && searching}
		<MetadataSearch
			workId={work.id}
			title={seriesName ?? work.title}
			{author}
			{comic}
			autoSearch
			onapplied={() => done(t('web.identify.applied'))}
		/>
	{/if}
</Modal>

<style>
	p,
	h3 {
		margin: 0;
	}

	h3 {
		font-size: var(--text-base);
	}

	.where {
		list-style: none;
		margin: 0;
		padding: 0;
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}

	.candidates {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 20rem), 1fr));
		gap: 0.75rem;
	}
</style>
