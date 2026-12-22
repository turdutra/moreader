<script lang="ts">
	// The Series view of the Library: every series, or with filters the ones with at least one
	// matching volume ("3 of 7 as audiobook"). The server lists and counts them, a page at a time.
	import { resolve } from '$app/paths';
	import { onDestroy, untrack } from 'svelte';
	import { listSeries, seriesCoverWorkId, type SeriesSummary } from '../../api/comics';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import {
		filterCount,
		filterQuery,
		filtersText,
		isEmpty,
		type LibraryFilters
	} from '../../library/filters';
	import type { ViewState } from '../../library/view';
	import type { Selection } from '../../library/selection.svelte';
	import { buildQuery } from '../../url';
	import Cover from '../Cover.svelte';
	import SelectTick from './SelectTick.svelte';

	const PAGE_SIZE = 48;

	interface Props {
		filter: ViewState;
		filters: LibraryFilters;
		sort: string;
		/** Drop the search (and, when nothing else narrows, keep the filters off). */
		onclearsearch: () => void;
		onclearfilters: () => void;
		/** Gives the cards tick boxes (ADR 0028). */
		selection?: Selection;
		/** Another value: something changed, read the list again (keeping it on screen). */
		version?: number;
		/** How many series match, null while that is not known. */
		ontotal?: (total: number | null) => void;
	}

	let {
		filter,
		filters,
		sort,
		onclearsearch,
		onclearfilters,
		selection,
		version = 0,
		ontotal
	}: Props = $props();

	let list = $state<SeriesSummary[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let generation = 0;
	/** The page being read, to stop it when the filters or the search change. */
	let abort: AbortController | null = null;

	const narrowed = $derived(!isEmpty(filters));
	/** What the list depends on: another value means another list. */
	const key = $derived(JSON.stringify([filter.q, filtersText(filters), filters.showHidden, sort]));
	const hasMore = $derived(list.length < total);
	const searched = $derived(filter.q !== '' || narrowed);

	function query(offset: number, signal: AbortSignal) {
		return listSeries({
			q: filter.q,
			filter: filtersText(filters),
			includeHidden: filters.showHidden,
			sort,
			limit: PAGE_SIZE,
			offset,
			signal
		});
	}

	/** `quiet`: the same list again, so what is shown stays until the answer. */
	async function load(quiet = false) {
		const mine = ++generation;
		abort?.abort();
		const stop = (abort = new AbortController());
		loading = !quiet;
		error = null;
		try {
			const page = await query(0, stop.signal);
			if (mine !== generation) return;
			list = page.items;
			total = page.total;
		} catch (e) {
			if (mine !== generation) return;
			error = errorMessage(e);
		} finally {
			if (mine === generation) loading = false;
		}
	}

	onDestroy(() => abort?.abort());

	$effect(() => {
		void key;
		untrack(() => void load());
	});

	let seen = untrack(() => version);
	$effect(() => {
		const next = version;
		untrack(() => {
			if (next === seen) return;
			seen = next;
			void load(loading === false);
		});
	});

	$effect(() => {
		const found = loading || error ? null : total;
		untrack(() => ontotal?.(found));
	});

	function pick(id: number, on: boolean, range: boolean) {
		selection?.pick(id, on, range ? list.map((s) => s.id) : undefined);
	}

	async function loadMore() {
		if (loading || loadingMore || !hasMore || !abort) return;
		const mine = generation;
		loadingMore = true;
		try {
			const page = await query(list.length, abort.signal);
			if (mine === generation) {
				list = [...list, ...page.items];
				total = page.total;
			}
		} catch (e) {
			if (mine === generation) error = errorMessage(e);
		} finally {
			loadingMore = false;
		}
	}

	let sentinel: HTMLElement | undefined = $state();
	$effect(() => {
		if (!sentinel || typeof IntersectionObserver === 'undefined') return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((e) => e.isIntersecting)) void loadMore();
			},
			{ rootMargin: '400px' }
		);
		observer.observe(sentinel);
		return () => observer.disconnect();
	});

	const carry = $derived(buildQuery(filterQuery(filters)));

	function countText(s: SeriesSummary): string {
		if (narrowed) {
			const args = { count: s.matching_count ?? s.work_count, total: s.work_count };
			// Words for one format filter alone.
			const formats = filterCount(filters) === filters.formats.length ? filters.formats : [];
			if (formats.length > 0) {
				if (formats.every((f) => f === 'audio')) return t('web.library.seriesAudio', args);
				if (formats.every((f) => f === 'comic')) return t('web.library.seriesComic', args);
				if (formats.every((f) => f !== 'audio' && f !== 'comic'))
					return t('web.library.seriesEbook', args);
			}
			return t('web.library.seriesMatch', args);
		}
		const base = t('common.books', { count: s.work_count });
		return typeof s.finished_count === 'number' && s.finished_count > 0
			? `${base} · ${t('web.series.readCount', { count: s.finished_count })}`
			: base;
	}
</script>

{#if !loading && !error}
	<p class="count muted" role="status">
		{t('common.seriesCount', { count: total })}
	</p>
{/if}

{#if error}
	<p class="alert" role="alert">{error}</p>
	<p>
		<button class="btn secondary" onclick={() => void load()}>{t('common.retry')}</button>
	</p>
{:else if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if list.length === 0}
	<div class="card empty" data-testid="empty">
		{#if searched}
			<h2>{t('web.series.noMatches')}</h2>
			<p class="muted">{t('web.series.noMatchesBody')}</p>
			{#if narrowed && filter.q !== ''}
				<button class="btn secondary" onclick={onclearfilters}>
					{t('web.library.searchUnfiltered')}
				</button>
			{:else if narrowed}
				<button class="btn secondary" onclick={onclearfilters}>{t('common.clearFilter')}</button>
			{:else}
				<button class="btn secondary" onclick={onclearsearch}>{t('common.clearSearch')}</button>
			{/if}
		{:else}
			<h2>{t('common.noSeries')}</h2>
			<p class="muted">{t('web.series.emptyBody')}</p>
		{/if}
	</div>
{:else}
	<ul class="grid" data-testid="series-grid">
		{#each list as series (series.id)}
			<li class="selectable">
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, plus a query -->
				<a class="book" href="{resolve('/series/[id]', { id: String(series.id) })}{carry}">
					<Cover
						workId={seriesCoverWorkId(series) ?? 0}
						title={series.name}
						hasCover={seriesCoverWorkId(series) !== null}
					/>
					<span class="title">{series.name}</span>
					<span class="by muted">{countText(series)}</span>
				</a>
				{#if selection}
					<SelectTick
						label={t('web.work.select', { title: series.name })}
						selected={selection.ids.has(series.id)}
						always={selection.active}
						onpick={(on, range) => pick(series.id, on, range)}
					/>
				{/if}
			</li>
		{/each}
	</ul>
	{#if hasMore}
		<div bind:this={sentinel} class="sentinel">
			{#if loadingMore}
				<p class="muted" role="status">{t('common.loadingMore')}</p>
			{:else}
				<button class="btn secondary" onclick={() => void loadMore()}>
					{t('common.loadMore')}
				</button>
			{/if}
		</div>
	{/if}
{/if}

<style>
	.count {
		text-align: right;
		font-size: 0.9rem;
		margin: 0 0 0.75rem;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(8.5rem, 1fr));
		gap: 1.25rem 1rem;
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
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

	.sentinel {
		display: grid;
		justify-items: center;
		padding: 1.5rem 0;
		min-height: 2rem;
	}

	.empty {
		text-align: center;
		padding: 2.5rem 1rem;
	}

	.empty p {
		margin: 0 0 1rem;
	}
</style>
