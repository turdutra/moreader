<script lang="ts">
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { listContinue, type ContinueEntry } from '../api/progress';
	import { formatClock, joinNames } from '../format';
	import { t } from '../i18n/index.svelte';
	import { openAudio, player } from '../player/player.svelte';
	import Cover from './Cover.svelte';

	let entries = $state<ContinueEntry[]>([]);

	onMount(() => {
		let current = true;
		// The row is a convenience: a failure just leaves it out.
		listContinue(12)
			.then((list) => {
				if (current) entries = list;
			})
			.catch(() => undefined);
		return () => {
			current = false;
		};
	});

	const KIND = {
		epub: 'web.continue.reading',
		pdf: 'web.continue.reading',
		audio: 'web.continue.listening'
	} as const;
</script>

{#if entries.length > 0}
	<section class="continue" aria-labelledby="continue-heading" data-testid="continue-row">
		<h2 id="continue-heading">{t('common.continue')}</h2>
		<ul>
			{#each entries as entry (entry.item_id)}
				<li>
					{#snippet body()}
						<Cover
							workId={entry.work_id}
							title={entry.title}
							by={joinNames(entry.authors)}
							hasCover={entry.cover_url !== null && entry.cover_url !== undefined}
						/>
						<span class="title">{entry.title}</span>
						<span class="muted by">
							{t(KIND[entry.kind] ?? 'web.continue.reading')} · {Math.round(entry.percent)}%
							{#if entry.kind === 'audio' && entry.position_s}· {formatClock(entry.position_s)}{/if}
						</span>
						<span
							class="meter"
							role="progressbar"
							aria-label={t('web.continue.progress')}
							aria-valuemin="0"
							aria-valuemax="100"
							aria-valuenow={Math.round(entry.percent)}
						>
							<span style:width="{Math.min(100, Math.max(0, entry.percent))}%"></span>
						</span>
					{/snippet}
					{#if entry.kind === 'audio'}
						<button
							class="card-link"
							aria-label={t('web.continue.listenTo', { title: entry.title })}
							aria-pressed={player.itemId === entry.item_id && player.playing}
							onclick={() => openAudio(entry.item_id, { autoplay: true })}
						>
							{@render body()}
						</button>
					{:else}
						<a
							class="card-link"
							href={resolve('/read/[itemId]', { itemId: String(entry.item_id) })}
							aria-label={t('web.continue.read', { title: entry.title })}
						>
							{@render body()}
						</a>
					{/if}
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	.continue {
		margin-bottom: 1.75rem;
	}

	ul {
		display: flex;
		gap: 1rem;
		list-style: none;
		margin: 0;
		padding: 0 0 0.5rem;
		overflow-x: auto;
		scroll-snap-type: x proximity;
	}

	li {
		flex: 0 0 8.5rem;
		scroll-snap-align: start;
	}

	.card-link {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.25rem;
		width: 100%;
		padding: 0;
		border: 0;
		background: transparent;
		color: inherit;
		font: inherit;
		text-align: left;
		text-decoration: none;
		cursor: pointer;
		border-radius: 8px;
	}

	.card-link:hover .title {
		color: var(--accent);
	}

	.title {
		font-weight: 600;
		line-height: 1.25;
		margin-top: 0.35rem;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
	}

	.by {
		font-size: 0.82rem;
		line-height: 1.25;
	}

	.meter {
		display: block;
		width: 100%;
		height: 4px;
		border-radius: 2px;
		background: var(--border);
		overflow: hidden;
	}

	.meter span {
		display: block;
		height: 100%;
		background: var(--accent);
	}
</style>
