<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { listSeries, seriesCoverWorkId, type SeriesSummary } from '../../lib/api/comics';
	import { listLibrarySummaries, type LibrarySummary } from '../../lib/api/libraries';
	import Cover from '../../lib/components/Cover.svelte';
	import LibraryTabs from '../../lib/components/LibraryTabs.svelte';
	import { errorMessage } from '../../lib/format';
	import { t } from '../../lib/i18n/index.svelte';
	import { parseSeriesFilter, seriesHref } from '../../lib/series';

	const PAGE_SIZE = 48;
	const SEARCH_DELAY_MS = 300;

	// The filter lives in the URL (?q=&library=) like the library page.
	const filter = $derived(parseSeriesFilter(page.url.searchParams));

	let searchText = $state(untrack(() => filter.q));
	let searchInput: HTMLInputElement | undefined = $state();
	let debounce: ReturnType<typeof setTimeout> | undefined;

	let list = $state<SeriesSummary[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let generation = 0; // answers of an older filter are dropped

	const hasMore = $derived(list.length < total);
	const filtered = $derived(filter.q !== '' || filter.library !== null);

	let libraries = $state<LibrarySummary[]>([]);
	onMount(() => {
		listLibrarySummaries().then(
			(l) => (libraries = l.filter((x) => !x.hidden)),
			() => {}
		);
	});

	async function load(q: string, library: number | null, offset: number) {
		const mine = generation;
		try {
			const result = await listSeries({
				q,
				libraryId: library ?? undefined,
				limit: PAGE_SIZE,
				offset
			});
			if (mine !== generation) return;
			list = offset === 0 ? result.items : [...list, ...result.items];
			total = result.total;
			error = null;
		} catch (e) {
			if (mine !== generation) return;
			error = errorMessage(e);
		} finally {
			if (mine === generation) {
				loading = false;
				loadingMore = false;
			}
		}
	}

	function reload() {
		generation += 1;
		list = [];
		total = 0;
		loading = true;
		loadingMore = false;
		void load(filter.q, filter.library, 0);
	}

	$effect(() => {
		const { q, library } = filter; // both are dependencies of this effect
		untrack(() => {
			if (searchInput !== document.activeElement && searchText.trim() !== q) searchText = q;
			void library;
			reload();
		});
	});

	function loadMore() {
		if (loading || loadingMore || !hasMore) return;
		loadingMore = true;
		void load(filter.q, filter.library, list.length);
	}

	function navigate(next: { q: string; library: number | null }) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(seriesHref(next), { replace: true, reset: false });
	}

	function onSearchInput() {
		clearTimeout(debounce);
		debounce = setTimeout(
			() => navigate({ q: searchText, library: filter.library }),
			SEARCH_DELAY_MS
		);
	}

	function onLibraryChange(event: Event) {
		const value = (event.currentTarget as HTMLSelectElement).value;
		navigate({ q: filter.q, library: value === '' ? null : Number(value) });
	}

	function clearFilter() {
		searchText = '';
		navigate({ q: '', library: null });
	}

	let sentinel: HTMLElement | undefined = $state();
	$effect(() => {
		if (!sentinel || typeof IntersectionObserver === 'undefined') return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((e) => e.isIntersecting)) loadMore();
			},
			{ rootMargin: '400px' }
		);
		observer.observe(sentinel);
		return () => observer.disconnect();
	});

	function countText(s: SeriesSummary): string {
		const base = t('common.books', { count: s.work_count });
		return typeof s.finished_count === 'number' && s.finished_count > 0
			? `${base} · ${t('web.series.readCount', { count: s.finished_count })}`
			: base;
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.series') })}</title>
</svelte:head>

<h1 class="visually-hidden">{t('common.series')}</h1>

<LibraryTabs active="series" q={filter.q} library={filter.library} />

<form class="toolbar" role="search" onsubmit={(e) => e.preventDefault()}>
	<label class="visually-hidden" for="search">{t('common.searchSeries')}</label>
	<input
		id="search"
		type="search"
		placeholder={t('common.searchSeriesPlaceholder')}
		autocomplete="off"
		bind:this={searchInput}
		bind:value={searchText}
		oninput={onSearchInput}
	/>
	{#if libraries.length > 1}
		<label class="visually-hidden" for="library">{t('common.library')}</label>
		<select id="library" value={filter.library ?? ''} onchange={onLibraryChange}>
			<option value="">{t('common.allLibraries')}</option>
			{#each libraries as library (library.id)}
				<option value={library.id}>{library.name}</option>
			{/each}
		</select>
	{/if}
	{#if !loading && !error}
		<span class="count muted" role="status">{t('common.seriesCount', { count: total })}</span>
	{/if}
</form>

{#if error}
	<p class="alert" role="alert">{error}</p>
	<p><button class="btn secondary" onclick={reload}>{t('common.retry')}</button></p>
{:else if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if list.length === 0}
	<div class="card empty" data-testid="empty">
		{#if filtered}
			<h2>{t('web.series.noMatches')}</h2>
			<p class="muted">{t('web.series.noMatchesBody')}</p>
			<button class="btn secondary" onclick={clearFilter}>{t('common.clearSearch')}</button>
		{:else}
			<h2>{t('common.noSeries')}</h2>
			<p class="muted">{t('web.series.emptyBody')}</p>
		{/if}
	</div>
{:else}
	<ul class="grid" data-testid="series-grid">
		{#each list as series (series.id)}
			<li>
				<a class="book" href={resolve('/series/[id]', { id: String(series.id) })}>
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
	<div bind:this={sentinel} class="sentinel">
		{#if loadingMore}
			<p class="muted" role="status">{t('common.loadingMore')}</p>
		{:else if hasMore}
			<button class="btn secondary" onclick={loadMore}>{t('common.loadMore')}</button>
		{/if}
	</div>
{/if}

<style>
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
		margin-bottom: 1.25rem;
	}

	.toolbar input {
		flex: 1 1 14rem;
	}

	.count {
		margin-left: auto;
		font-size: 0.9rem;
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
