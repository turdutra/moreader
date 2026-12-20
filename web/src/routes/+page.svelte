<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { listLibrarySummaries, type LibrarySummary } from '../lib/api/libraries';
	import { listWorks, type ItemKind, type WorkSummary } from '../lib/api/works';
	import ContinueRow from '../lib/components/ContinueRow.svelte';
	import Cover from '../lib/components/Cover.svelte';
	import LibraryTabs from '../lib/components/LibraryTabs.svelte';
	import Stars from '../lib/components/Stars.svelte';
	import KindBadge from '../lib/components/KindBadge.svelte';
	import type { ComicWorkSummary } from '../lib/api/comics';
	import { errorMessage, groupCredits, joinNames } from '../lib/format';
	import { seriesCardLabel } from '../lib/series';
	import { session } from '../lib/session.svelte';
	import { libraryHref, parseLibraryFilter } from '../lib/url';

	const PAGE_SIZE = 48;
	const SEARCH_DELAY_MS = 300;

	// The filter lives in the URL (?q=&kind=&library=) so it survives reloads and can be shared.
	const filter = $derived(parseLibraryFilter(page.url.searchParams));

	let searchText = $state(untrack(() => filter.q));
	let searchInput: HTMLInputElement | undefined = $state();
	let debounce: ReturnType<typeof setTimeout> | undefined;

	let works = $state<WorkSummary[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let generation = 0; // answers of an older filter are dropped

	const hasMore = $derived(works.length < total);
	const isAdmin = $derived(session.user?.role === 'admin');
	const filtered = $derived(filter.q !== '' || filter.kind !== null || filter.library !== null);

	// The library filter only makes sense with several libraries. A failure just hides it.
	let libraries = $state<LibrarySummary[]>([]);
	onMount(() => {
		listLibrarySummaries().then(
			(list) => (libraries = list),
			() => {}
		);
	});

	async function load(q: string, kind: ItemKind | null, library: number | null, offset: number) {
		const mine = generation;
		try {
			const result = await listWorks({
				q,
				kind: kind ?? undefined,
				libraryId: library ?? undefined,
				limit: PAGE_SIZE,
				offset
			});
			if (mine !== generation) return;
			works = offset === 0 ? result.items : [...works, ...result.items];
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
		works = [];
		total = 0;
		loading = true;
		loadingMore = false;
		void load(filter.q, filter.kind, filter.library, 0);
	}

	// A new filter starts a new list.
	$effect(() => {
		const { q, kind, library } = filter; // all are dependencies of this effect
		untrack(() => {
			// Back/forward changed the URL: show it in the box, unless the user is typing there.
			if (searchInput !== document.activeElement && searchText.trim() !== q) searchText = q;
			void kind;
			void library;
			reload();
		});
	});

	function loadMore() {
		if (loading || loadingMore || !hasMore) return;
		loadingMore = true;
		void load(filter.q, filter.kind, filter.library, works.length);
	}

	function navigate(next: { q: string; kind: ItemKind | null; library: number | null }) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(libraryHref(next), { replace: true, reset: false });
	}

	function onSearchInput() {
		clearTimeout(debounce);
		debounce = setTimeout(
			() => navigate({ q: searchText, kind: filter.kind, library: filter.library }),
			SEARCH_DELAY_MS
		);
	}

	function onKindChange(event: Event) {
		const value = (event.currentTarget as HTMLSelectElement).value;
		navigate({
			q: filter.q,
			kind: value === '' ? null : (value as ItemKind),
			library: filter.library
		});
	}

	function onLibraryChange(event: Event) {
		const value = (event.currentTarget as HTMLSelectElement).value;
		navigate({ q: filter.q, kind: filter.kind, library: value === '' ? null : Number(value) });
	}

	function clearFilter() {
		searchText = '';
		navigate({ q: '', kind: null, library: null });
	}

	// Infinite scroll: load the next page when the sentinel comes into view.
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

	function creditLine(work: WorkSummary): string {
		const groups = groupCredits(work.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : work.authors);
	}
</script>

<svelte:head>
	<title>Library · moreader</title>
</svelte:head>

<h1 class="visually-hidden">Library</h1>

{#if !filtered}<ContinueRow />{/if}

<LibraryTabs active="books" q={filter.q} library={filter.library} />

<form class="toolbar" role="search" onsubmit={(e) => e.preventDefault()}>
	<label class="visually-hidden" for="search">Search title, author or series</label>
	<input
		id="search"
		type="search"
		placeholder="Search title or author…"
		autocomplete="off"
		bind:this={searchInput}
		bind:value={searchText}
		oninput={onSearchInput}
	/>
	{#if libraries.length > 1}
		<label class="visually-hidden" for="library">Library</label>
		<select id="library" value={filter.library ?? ''} onchange={onLibraryChange}>
			<option value="">All libraries</option>
			{#each libraries as library (library.id)}
				<option value={library.id}>{library.name} ({library.work_count})</option>
			{/each}
		</select>
	{/if}
	<label class="visually-hidden" for="kind">Format</label>
	<select id="kind" value={filter.kind ?? ''} onchange={onKindChange}>
		<option value="">All formats</option>
		<option value="epub">EPUB</option>
		<option value="pdf">PDF</option>
		<option value="audio">Audiobooks</option>
		<option value="comic">Comics and manga</option>
		<option value="mobi">MOBI / AZW3</option>
		<option value="fb2">FB2</option>
	</select>
	{#if !loading && !error}
		<span class="count muted" role="status">
			{total}
			{total === 1 ? 'book' : 'books'}
		</span>
	{/if}
</form>

{#if error}
	<p class="alert" role="alert">{error}</p>
	<p><button class="btn secondary" onclick={reload}>Try again</button></p>
{:else if loading}
	<p class="muted" role="status">Loading…</p>
{:else if works.length === 0}
	<div class="card empty" data-testid="empty">
		{#if filtered}
			<h2>No matches</h2>
			<p class="muted">No book fits this search.</p>
			<button class="btn secondary" onclick={clearFilter}>Clear search</button>
		{:else if isAdmin}
			<h2>Your library is empty</h2>
			<p class="muted">Add a library folder, then scan it to find your books.</p>
			<a class="btn" href={resolve('/admin')}>Add a library</a>
		{:else}
			<h2>No books yet</h2>
			<p class="muted">Ask an administrator to add a library.</p>
		{/if}
	</div>
{:else}
	<ul class="grid">
		{#each works as work (work.id)}
			<li>
				<a class="book" href={resolve('/works/[id]', { id: String(work.id) })}>
					<span class="coverwrap">
						<Cover
							workId={work.id}
							title={work.title}
							by={creditLine(work)}
							hasCover={work.cover_url !== null && work.cover_url !== undefined}
						/>
						{#if work.my_read_status === 'finished'}
							<span class="finished" data-testid="finished" title="Finished">
								<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
									<path d="M3.5 8.5l3 3 6-7" />
								</svg>
								<span class="visually-hidden">Finished</span>
							</span>
						{/if}
					</span>
					<span class="title">{work.title}</span>
					{#if creditLine(work)}<span class="by muted">{creditLine(work)}</span>{/if}
					{#if seriesCardLabel(work as ComicWorkSummary)}
						<span class="by muted" data-testid="series-label">
							{seriesCardLabel(work as ComicWorkSummary)}
						</span>
					{/if}
					{#if work.my_rating_half_stars}
						<Stars halfStars={work.my_rating_half_stars} size="0.9rem" />
					{/if}
					<KindBadge kinds={work.kinds} missing={work.missing} />
				</a>
			</li>
		{/each}
	</ul>
	<div bind:this={sentinel} class="sentinel">
		{#if loadingMore}
			<p class="muted" role="status">Loading more…</p>
		{:else if hasMore}
			<button class="btn secondary" onclick={loadMore}>Load more</button>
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

	.coverwrap {
		position: relative;
		display: block;
		width: 100%;
	}

	.finished {
		position: absolute;
		top: 0.35rem;
		right: 0.35rem;
		width: 1.4rem;
		height: 1.4rem;
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: var(--ok);
		color: var(--bg);
		box-shadow: 0 1px 3px rgb(0 0 0 / 0.4);
	}

	.finished svg {
		width: 1rem;
		height: 1rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.2;
		stroke-linecap: round;
		stroke-linejoin: round;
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
		display: -webkit-box;
		-webkit-line-clamp: 1;
		line-clamp: 1;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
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
