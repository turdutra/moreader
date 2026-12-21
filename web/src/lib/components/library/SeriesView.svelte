<script lang="ts">
	// The Series view of the Library: every series, or with chips the ones with at least one
	// matching volume ("3 of 7 as audiobook").
	import { resolve } from '$app/paths';
	import { onDestroy, untrack } from 'svelte';
	import { listSeries, seriesCoverWorkId, type SeriesSummary } from '../../api/comics';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { countBySeries, matchingWorks } from '../../library/counts';
	import { chipFilter, chipsActive, type ViewState } from '../../library/view';
	import { buildQuery } from '../../url';
	import Cover from '../Cover.svelte';

	const PAGE_SIZE = 48;
	/** With chips every series is read, to count. */
	const BULK = 200;

	let { filter, onclear }: { filter: ViewState; onclear: () => void } = $props();

	let list = $state<SeriesSummary[]>([]);
	let total = $state(0);
	let matching = $state<Map<number, number> | null>(null);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let generation = 0;

	const chips = $derived(chipsActive(filter));
	const shown = $derived(matching ? list.filter((s) => (matching?.get(s.id) ?? 0) > 0) : list);
	/** With chips the list is whole but drawn a page at a time. */
	let visible = $state(PAGE_SIZE);
	const drawn = $derived(matching ? shown.slice(0, visible) : shown);
	const hasMore = $derived(matching ? visible < shown.length : list.length < total);
	const searched = $derived(filter.q !== '' || filter.library !== null || chips);

	function query(f: ViewState, offset: number, limit: number, signal?: AbortSignal) {
		return listSeries({ q: f.q, libraryId: f.library ?? undefined, limit, offset, signal });
	}

	/** The books the chips match, per series. The search words do not change them: kept. */
	let works: { key: string; abort: AbortController; counts: Promise<Map<number, number>> } | null =
		null;
	/** The list being loaded, to stop it when another replaces it. */
	let loadingList: AbortController | null = null;

	function countsFor(f: ViewState): Promise<Map<number, number>> {
		const key = JSON.stringify([f.kind, f.filter ?? null, f.library]);
		if (works?.key === key) return works.counts;
		works?.abort.abort();
		const abort = new AbortController();
		const counts = matchingWorks({
			filter: chipFilter(f),
			libraryId: f.library,
			signal: abort.signal
		}).then(countBySeries);
		works = { key, abort, counts };
		counts.catch(() => {
			if (works?.counts === counts) works = null;
		});
		return counts;
	}

	onDestroy(() => {
		works?.abort.abort();
		loadingList?.abort();
	});

	async function load(f: ViewState) {
		const mine = ++generation;
		loadingList?.abort();
		const abort = (loadingList = new AbortController());
		loading = true;
		error = null;
		visible = PAGE_SIZE;
		try {
			if (chipsActive(f)) {
				const [all, counts] = await Promise.all([
					(async () => {
						const found: SeriesSummary[] = [];
						for (;;) {
							abort.signal.throwIfAborted();
							const page = await query(f, found.length, BULK, abort.signal);
							found.push(...page.items);
							if (page.items.length === 0 || found.length >= page.total) return found;
						}
					})(),
					countsFor(f)
				]);
				if (mine !== generation) return;
				list = all;
				total = all.length;
				matching = counts;
			} else {
				const page = await query(f, 0, PAGE_SIZE, abort.signal);
				if (mine !== generation) return;
				list = page.items;
				total = page.total;
				matching = null;
			}
		} catch (e) {
			if (mine !== generation) return;
			error = errorMessage(e);
		} finally {
			if (mine === generation) loading = false;
		}
	}

	$effect(() => {
		const { q, library, kind, filter: custom } = filter;
		void [q, library, kind, custom];
		untrack(() => void load(filter));
	});

	async function loadMore() {
		if (loading || loadingMore || !hasMore) return;
		// With chips everything is here already: only more of it is drawn.
		if (matching) {
			visible += PAGE_SIZE;
			return;
		}
		const mine = generation;
		loadingMore = true;
		try {
			const page = await query(filter, list.length, PAGE_SIZE);
			if (mine === generation) {
				list = [...list, ...page.items];
				total = page.total;
			}
		} catch (e) {
			error = errorMessage(e);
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

	const carry = $derived(buildQuery({ kind: filter.kind, filter: filter.filter }));

	function countText(s: SeriesSummary): string {
		if (matching) {
			const count = matching.get(s.id) ?? 0;
			const args = { count, total: s.work_count };
			if (filter.kind === 'audio') return t('web.library.seriesAudio', args);
			if (filter.kind === 'comic') return t('web.library.seriesComic', args);
			if (filter.kind && !filter.filter) return t('web.library.seriesEbook', args);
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
		{t('common.seriesCount', { count: matching ? shown.length : total })}
	</p>
{/if}

{#if error}
	<p class="alert" role="alert">{error}</p>
	<p>
		<button class="btn secondary" onclick={() => void load(filter)}>{t('common.retry')}</button>
	</p>
{:else if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if shown.length === 0}
	<div class="card empty" data-testid="empty">
		{#if searched}
			<h2>{t('web.series.noMatches')}</h2>
			<p class="muted">{t('web.series.noMatchesBody')}</p>
			<button class="btn secondary" onclick={onclear}>{t('common.clearSearch')}</button>
		{:else}
			<h2>{t('common.noSeries')}</h2>
			<p class="muted">{t('web.series.emptyBody')}</p>
		{/if}
	</div>
{:else}
	<ul class="grid" data-testid="series-grid">
		{#each drawn as series (series.id)}
			<li>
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
