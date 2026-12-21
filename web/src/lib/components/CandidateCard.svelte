<script lang="ts">
	// One candidate from a metadata provider, to compare with the book and choose.
	import type { CandidateInfo } from '../api/metadata';
	import { joinText } from '../format';
	import { t } from '../i18n/index.svelte';
	import { candidateDetails, scoreLevel, scorePercent } from '../metadata';

	interface Props {
		candidate: CandidateInfo;
		busy?: boolean;
		label?: string;
		onuse: (candidate: CandidateInfo) => void;
	}

	let { candidate, busy = false, label, onuse }: Props = $props();

	let coverFailed = $state(false);
	const showCover = $derived(!!candidate.cover_url && !coverFailed);
	const series = $derived(
		candidate.series
			? `${candidate.series}${candidate.series_index != null ? ` #${candidate.series_index}` : ''}`
			: ''
	);
</script>

<article class="candidate" data-testid="candidate">
	<div class="cover">
		{#if showCover}
			<img
				src={candidate.cover_url}
				alt=""
				loading="lazy"
				decoding="async"
				onerror={() => (coverFailed = true)}
			/>
		{:else}
			<span class="none" aria-hidden="true">{t('web.candidate.noCover')}</span>
		{/if}
	</div>
	<div class="body">
		<div class="head">
			<h3>{candidate.title}</h3>
			<span class="score {scoreLevel(candidate.score)}" title={t('web.candidate.fit')}>
				{scorePercent(candidate.score)}
			</span>
		</div>
		{#if candidate.subtitle}<p class="sub">{candidate.subtitle}</p>{/if}
		{#if candidate.authors.length > 0}<p class="line">{joinText(candidate.authors)}</p>{/if}
		{#if candidate.narrators.length > 0}
			<p class="line muted">{t('web.book.narratedBy', { names: joinText(candidate.narrators) })}</p>
		{/if}
		{#if series}<p class="line muted">{series}</p>{/if}
		<p class="line muted small">{candidateDetails(candidate)}</p>
		{#if candidate.isbn || candidate.asin}
			<p class="line muted small">
				{candidate.isbn ? `ISBN ${candidate.isbn}` : ''}
				{candidate.asin ? `ASIN ${candidate.asin}` : ''}
			</p>
		{/if}
		{#if candidate.description}
			<!-- Plain text only: never {@html}. -->
			<p class="desc">{candidate.description}</p>
		{/if}
		<button class="btn small" disabled={busy} onclick={() => onuse(candidate)}>
			{label ?? t('web.candidate.use')}
		</button>
	</div>
</article>

<style>
	.candidate {
		display: grid;
		grid-template-columns: 4.5rem 1fr;
		gap: 0.75rem;
		padding: 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--bg);
		min-width: 0;
	}

	.cover {
		aspect-ratio: 2 / 3;
		border-radius: 4px;
		overflow: hidden;
		background: var(--surface);
		border: 1px solid var(--border);
		display: grid;
		place-items: center;
	}

	.cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}

	.none {
		font-size: 0.7rem;
		color: var(--muted);
	}

	.body {
		display: grid;
		gap: 0.15rem;
		align-content: start;
		min-width: 0;
	}

	.head {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		justify-content: space-between;
	}

	h3 {
		margin: 0;
		font-size: 1rem;
		overflow-wrap: anywhere;
	}

	.score {
		flex: none;
		font-size: 0.8rem;
		font-weight: 700;
		padding: 0 0.45rem;
		border-radius: 999px;
		border: 1px solid currentColor;
	}

	.score.high {
		color: var(--ok);
	}

	.score.medium {
		color: var(--accent);
	}

	.score.low {
		color: var(--muted);
	}

	p {
		margin: 0;
	}

	.sub {
		color: var(--muted);
	}

	.line {
		overflow-wrap: anywhere;
	}

	.small {
		font-size: 0.8rem;
	}

	.desc {
		font-size: 0.85rem;
		color: var(--muted);
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
	}

	button {
		justify-self: start;
		margin-top: 0.35rem;
	}
</style>
