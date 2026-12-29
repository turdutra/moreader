<script lang="ts">
	// A series among the books (ADR 0034): the same card, with the covers of more books behind its
	// cover. It opens the series page.
	import { resolve } from '$app/paths';
	import { seriesCoverWorkId, type SeriesSummary } from '../../api/comics';
	import { t } from '../../i18n/index.svelte';
	import Cover from '../Cover.svelte';
	import KindBadge from '../KindBadge.svelte';
	import SelectTick from './SelectTick.svelte';

	interface Props {
		series: SeriesSummary;
		/** The line under the name: how many books, or how many match. */
		count: string;
		/** The query the series page is opened with (the filters). */
		carry?: string;
		/** Selecting is under way: the tick box shows without hovering. */
		selecting?: boolean;
		selected?: boolean;
		partial?: boolean;
		/** Gives the card a tick box. `range`: it was a shift-click. */
		onpick?: (on: boolean, range: boolean) => void;
	}

	let {
		series,
		count,
		carry = '',
		selecting = false,
		selected = false,
		partial = false,
		onpick
	}: Props = $props();

	const coverWorkId = $derived(seriesCoverWorkId(series));
</script>

<div class="card-item selectable" data-testid="series-card">
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, plus a query -->
	<a class="book" href="{resolve('/series/[id]', { id: String(series.id) })}{carry}">
		<span class="stack">
			<Cover workId={coverWorkId ?? 0} title={series.name} hasCover={coverWorkId !== null} />
		</span>
		<span class="title">{series.name}</span>
		<span class="by muted">
			<!-- The space is in the expression: Svelte trims it from the markup. -->
			<span class="visually-hidden">{`${t('common.seriesOne')}, `}</span>{count}
		</span>
		{#if series.kinds?.length}<KindBadge kinds={series.kinds} />{/if}
	</a>
	{#if onpick}
		<SelectTick
			label={t('web.work.select', { title: series.name })}
			{selected}
			{partial}
			always={selecting}
			{onpick}
		/>
	{/if}
</div>

<style>
	.card-item {
		position: relative;
	}

	.book {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.25rem;
		color: inherit;
		text-decoration: none;
		border-radius: 8px;
	}

	/* Two more covers behind the first, peeking out into the gap: the card keeps the size and the
	   cover shape of a book's. */
	.stack {
		position: relative;
		isolation: isolate;
		display: block;
		width: 100%;
	}

	.stack::before,
	.stack::after {
		content: '';
		position: absolute;
		inset: 0;
		z-index: -1;
		border: 1px solid var(--border-strong);
		border-radius: 6px;
		background: var(--surface-raised);
		transform: translate(4px, -4px);
	}

	.stack::after {
		z-index: -2;
		background: var(--border);
		transform: translate(8px, -8px);
	}

	.book:hover .title {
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
		font-size: 0.85rem;
		line-height: 1.25;
	}
</style>
