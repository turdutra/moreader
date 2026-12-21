<script lang="ts">
	// One work in the series list: its numbers and title, progress, and the buttons.
	import { resolve } from '$app/paths';
	import type { SeriesWork } from '../api/comics';
	import { t } from '../i18n/index.svelte';
	import { entryLabel, isFinishedWork, workPercent } from '../series';
	import Cover from './Cover.svelte';

	interface Props {
		work: SeriesWork;
		busy: boolean;
		onfinish: (work: SeriesWork) => void;
	}

	let { work, busy, onfinish }: Props = $props();

	const percent = $derived(workPercent(work));
	const finished = $derived(isFinishedWork(work));
	const label = $derived(entryLabel(work));
	const readHref = $derived(
		typeof work.item_id === 'number' && !work.missing
			? resolve('/read/[itemId]', { itemId: String(work.item_id) })
			: null
	);
</script>

<li class="work" data-testid="series-work">
	<div class="thumb">
		<Cover
			workId={work.id}
			title={work.title}
			hasCover={work.cover_url !== null && work.cover_url !== undefined}
		/>
	</div>
	<div class="body">
		<a class="name" href={resolve('/works/[id]', { id: String(work.id) })}>
			{#if label}<strong>{label}</strong> ·
			{/if}{work.title}
		</a>
		<div class="state">
			{#if finished}
				<span class="done">{t('common.finished')}</span>
			{:else if percent > 0}
				<span class="muted">{Math.round(percent)}%</span>
			{:else}
				<span class="muted">{t('common.unread')}</span>
			{/if}
			{#if work.missing}<span class="flag">{t('common.missing')}</span>{/if}
		</div>
		<span
			class="meter"
			role="progressbar"
			aria-label={t('web.series.progressOf', { title: work.title })}
			aria-valuemin="0"
			aria-valuemax="100"
			aria-valuenow={Math.round(finished ? 100 : percent)}
		>
			<span style:width="{finished ? 100 : percent}%"></span>
		</span>
	</div>
	<div class="actions">
		{#if readHref}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
			<a class="btn small" href={readHref}>
				{finished
					? t('web.series.readAgain')
					: percent > 0
						? t('common.continue')
						: t('common.read')}
			</a>
		{/if}
		{#if !finished}
			<button
				class="btn secondary small"
				disabled={busy}
				aria-label={t('web.series.markNamed', { name: label || work.title })}
				onclick={() => onfinish(work)}
			>
				{t('web.series.mark')}
			</button>
		{/if}
	</div>
</li>

<style>
	.work {
		display: grid;
		grid-template-columns: 3.5rem 1fr auto;
		gap: 0.75rem;
		align-items: center;
		padding: 0.5rem 0.75rem;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}

	@media (max-width: 36rem) {
		.work {
			grid-template-columns: 3rem 1fr;
		}

		.actions {
			grid-column: 1 / -1;
		}
	}

	.body {
		display: grid;
		gap: 0.2rem;
		min-width: 0;
	}

	.name {
		color: var(--text);
		text-decoration: none;
		overflow-wrap: anywhere;
	}

	.name:hover {
		color: var(--accent);
	}

	.state {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		font-size: 0.85rem;
	}

	.done {
		color: var(--ok);
		font-weight: 600;
	}

	.flag {
		color: var(--danger);
		border: 1px solid var(--danger);
		border-radius: 999px;
		padding: 0 0.5rem;
		font-size: 0.75rem;
		font-weight: 600;
		text-transform: uppercase;
	}

	.meter {
		display: block;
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

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
</style>
