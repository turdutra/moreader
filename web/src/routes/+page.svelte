<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { SvelteMap } from 'svelte/reactivity';
	import { listLibrarySummaries, type LibrarySummary } from '../lib/api/libraries';
	import type { SeriesSummary } from '../lib/api/comics';
	import { listLibrary, listLibraryIds, type LibraryEntry } from '../lib/api/library';
	import { ageRatings } from '../lib/api/organise';
	import ContinueRow from '../lib/components/ContinueRow.svelte';
	import FilterDialog from '../lib/components/library/FilterDialog.svelte';
	import FolderDialog from '../lib/components/FolderDialog.svelte';
	import LibraryTabs from '../lib/components/LibraryTabs.svelte';
	import FoldersView from '../lib/components/library/FoldersView.svelte';
	import SeriesCard from '../lib/components/library/SeriesCard.svelte';
	import SelectionMenu from '../lib/components/library/SelectionMenu.svelte';
	import WorkGrid from '../lib/components/WorkGrid.svelte';
	import { errorMessage } from '../lib/format';
	import { t } from '../lib/i18n/index.svelte';
	import { loadFolders, organisationOn, refreshFolders } from '../lib/organise/folders.svelte';
	import { session } from '../lib/session.svelte';
	import {
		applied,
		currentFilters,
		defaultFilters,
		defaultSort,
		makeDefault
	} from '../lib/library/applied.svelte';
	import {
		emptyFilters,
		filterCount,
		filtersJson,
		filtersText,
		filterQuery,
		isEmpty,
		parseFilters,
		sameFilters,
		type LibraryFilters
	} from '../lib/library/filters';
	import { filterLabels } from '../lib/library/labels';
	import {
		loadLastView,
		parseViewState,
		saveLastView,
		viewHref,
		viewMemory,
		VIEWS,
		type LibraryView,
		type ViewState
	} from '../lib/library/view';
	import { chooseLibrarySort } from '../lib/account.svelte';
	import SortMenu from '../lib/components/library/SortMenu.svelte';
	import { sum, unhideMany } from '../lib/library/actions';
	import { facetChoices, reviewCount } from '../lib/library/facets';
	import { MAX_SELECTED, Selection } from '../lib/library/selection.svelte';
	import {
		appendEntries,
		entryKey,
		entryWorks,
		seriesCountText,
		withWorks
	} from '../lib/library/entries';
	import { SeriesBooks } from '../lib/library/seriesBooks.svelte';
	import { effectiveSort, sortText, WORK_SORTS } from '../lib/library/sort';
	import { buildQuery } from '../lib/url';

	const PAGE_SIZE = 48;
	const SEARCH_DELAY_MS = 300;

	// The view, the search and the filters live in the URL (?view=&q=&format=&genre=&...) so that
	// they survive reloads and can be shared. Each view remembers its own search while the app
	// runs; the filters are shared.
	const here = $derived(parseViewState(page.url.searchParams));
	const view = $derived(here.view);
	/** What the address says, then what was applied, then the account's default. */
	const filters = $derived(currentFilters(page.url.searchParams));
	const fallback = $derived(defaultFilters());

	function storage(): Storage | null {
		try {
			return typeof localStorage === 'undefined' ? null : localStorage;
		} catch {
			return null;
		}
	}

	// Just started (nothing remembered) on the bare library: back to the view of last time.
	const startView =
		viewMemory.last === null && page.url.search === '' ? loadLastView(storage()) : 'books';

	/** An address of the library with these filters. */
	function hrefOf(next: ViewState, chosen: LibraryFilters): string {
		return viewHref(next, chosen, defaultFilters() !== null);
	}

	function replace(href: string) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(href, { replace: true, reset: false });
	}

	$effect(() => {
		const current = here;
		const named = parseFilters(page.url.searchParams);
		untrack(() => {
			if (startView !== 'books' && viewMemory.last === null) {
				viewMemory.remember({ view: startView, q: '', sort: null });
				replace(hrefOf(viewMemory.recall(startView), filters));
				return;
			}
			viewMemory.remember(current);
			saveLastView(storage(), current.view);
			// An old address of the Series view: its books are in the one list now.
			if (page.url.searchParams.get('view') === 'series') {
				if (named) applied.filters = named;
				replace(hrefOf(current, filters));
				return;
			}
			// An address that names filters is the choice from now on; one that does not is filled in,
			// so that a link or a reload keeps what is on.
			if (named) applied.filters = named;
			else if (!isEmpty(filters) || (applied.filters && defaultFilters()))
				replace(hrefOf(current, filters));
		});
	});

	const hrefs = $derived(
		Object.fromEntries(
			VIEWS.map((v) => [v, hrefOf(v === here.view ? here : viewMemory.recall(v), filters)])
		) as Record<LibraryView, string>
	);

	/** Folders, hiding and custom filters exist on this server (an older one has none of it). */
	const organise = $derived(organisationOn());

	let searchText = $state(untrack(() => here.q));
	let searchInput: HTMLInputElement | undefined = $state();
	let debounce: ReturnType<typeof setTimeout> | undefined;

	let entries = $state<LibraryEntry[]>([]);
	/** How many cards there are, and how many books they stand for. */
	let total = $state(0);
	let workTotal = $state(0);
	const works = $derived(entryWorks(entries));
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	/** What happened; `undo` holds the works that "Undo" shows again. */
	let note = $state<{ text: string; undo?: number[] } | null>(null);
	let actionError = $state<string | null>(null);
	let generation = 0; // answers of an older filter are dropped

	const hasMore = $derived(entries.length < total);
	const isAdmin = $derived(session.user?.role === 'admin');
	const mayIdentify = $derived(session.user?.can_identify === true);
	/** "Needs review" is only for those who may identify. */
	const usable = $derived<LibraryFilters>(
		mayIdentify ? filters : { ...filters, needsReview: false }
	);
	const count = $derived(organise ? filterCount(usable) : 0);
	const filtered = $derived(here.q !== '' || count > 0);
	// The sort of the books: the address, else the one chosen before, else the default.
	const sort = $derived(
		effectiveSort(WORK_SORTS, here.sort, viewMemory.recall('books').sort, defaultSort())
	);
	const sortValue = $derived(sortText(sort));
	/** What the list depends on: another value means another list. */
	const listKey = $derived(
		JSON.stringify([here.q, sortValue, filtersText(usable), usable.showHidden])
	);

	// The library filter only makes sense with several libraries. A failure just hides it.
	let libraries = $state<LibrarySummary[]>([]);
	onMount(() => {
		listLibrarySummaries().then(
			(list) => (libraries = list),
			() => {}
		);
	});
	const libraryName = (id: number) => libraries.find((l) => l.id === id)?.name ?? `#${id}`;

	const labels = $derived(filterLabels(usable, libraryName));
	const defaultDiffers = $derived(fallback !== null && !sameFilters(fallback, filters));

	// The filter dialog and the other dialogs.
	let dialogOpen = $state(false);
	/** How many books need review, for the choice in the dialog (null: not offered). */
	let toReview = $state<number | null>(null);
	/** The filter a new smart folder starts with. */
	let smartFilter = $state.raw<unknown>(undefined);

	// The choices of the dialog. A group is counted without its own condition, so that another of
	// its choices can still be added.
	let genres = $state<{ slug: string; count: number }[]>([]);
	let languages = $state<string[]>([]);
	let asked = 0;

	async function countFacets(chosen: LibraryFilters) {
		const mine = ++asked;
		try {
			const found = await facetChoices(chosen, here.q, usable.custom);
			if (mine !== asked) return;
			({ genres, languages } = found);
		} catch {
			// The dialog still has what is chosen.
		}
	}

	function openDialog() {
		dialogOpen = true;
		if (!mayIdentify) return;
		reviewCount(usable).then(
			(found) => (toReview = found),
			() => {}
		);
	}

	async function load(chosen: LibraryFilters, q: string, sort: string | null, offset: number) {
		const mine = generation;
		try {
			const result = await listLibrary({
				q,
				filter: organise ? filtersText(chosen) : undefined,
				sort: organise ? (sort ?? undefined) : undefined,
				includeHidden: organise && chosen.showHidden,
				limit: PAGE_SIZE,
				offset
			});
			if (mine !== generation) return;
			entries = offset === 0 ? result.items : appendEntries(entries, result.items);
			total = result.total;
			workTotal = result.work_total;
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

	// Selecting (ADR 0028). It lasts while the search and the filters change.
	const selection = new Selection();
	/** Goes up when books were hidden, shown or put in a folder. */
	let version = $state(0);
	const selectionTotal = $derived(
		// While what was typed is not searched yet, "Select all" would take the list before it.
		searchText.trim() !== here.q || loading || error ? null : workTotal
	);
	const selectQuery = $derived({
		q: here.q,
		filter: organise ? filtersText(usable) : undefined,
		sort: sortValue,
		includeHidden: usable.showHidden
	});

	$effect(() => {
		void view;
		untrack(() => selection.stop());
	});

	$effect(() => {
		const list = works;
		untrack(() => selection.seen(list));
	});

	// Series cards (ADR 0034): selecting one selects its matching books.
	const seriesBooks = new SeriesBooks();
	/** Ticks whose books are still being asked for. */
	const pending = new SvelteMap<number, boolean>();
	let picking: Promise<void> | null = null;

	/** The query for the matching books of one series. */
	const insideSeries = (id: number) => ({
		...selectQuery,
		filter: JSON.stringify(filtersJson(usable, [{ series: id }]))
	});

	// While selecting, the cards say whether their books are in.
	$effect(() => {
		const list = entries;
		if (!selection.active) return;
		if (!list.some((e) => e.series && !seriesBooks.get(e.series.id))) return;
		untrack(
			() =>
				void seriesBooks.learn(list, () => listLibraryIds(selectQuery).then((found) => found.ids))
		);
	});

	function put(ids: number[], on: boolean) {
		if (!on) selection.remove(ids);
		else if (!selection.add(ids))
			actionError = t('web.library.selectionLimit', { count: MAX_SELECTED });
	}

	/** Tick or untick a card, or on a shift-click everything up to the card ticked before. */
	function pickCard(key: string, on: boolean, range: boolean) {
		const keys = new Set(selection.span(key, range ? entries.map(entryKey) : undefined));
		const chosen = entries.filter((e) => keys.has(entryKey(e)));
		const known = chosen.map((e) => (e.series ? seriesBooks.get(e.series.id) : [e.work!.id]));
		// At once where nothing has to be asked for, and in the order of the clicks.
		if (!picking && known.every((ids) => ids !== undefined)) {
			put(known.flat() as number[], on);
			return;
		}
		const epoch = selection.epoch;
		const asked = listKey;
		for (const e of chosen) if (e.series) pending.set(e.series.id, on);
		const next: Promise<void> = (picking ?? Promise.resolve())
			.then(async () => {
				const ids: number[] = [];
				for (const [i, e] of chosen.entries()) {
					const books =
						known[i] ??
						(await seriesBooks.of(e.series!.id, () =>
							listLibraryIds(insideSeries(e.series!.id)).then((found) => found.ids)
						));
					ids.push(...books);
				}
				if (epoch === selection.epoch && asked === listKey) put(ids, on);
			})
			.catch((e) => {
				actionError = errorMessage(e);
			})
			.finally(() => {
				if (picking !== next) return;
				picking = null;
				pending.clear();
			});
		picking = next;
	}

	/** How much of a series card is selected. */
	function picked(series: SeriesSummary): { selected: boolean; partial: boolean } {
		const wanted = pending.get(series.id);
		if (wanted !== undefined) return { selected: wanted, partial: false };
		const books = seriesBooks.get(series.id) ?? [];
		const chosen = books.filter((id) => selection.ids.has(id)).length;
		const all = books.length > 0 && chosen === books.length;
		return { selected: all, partial: chosen > 0 && !all };
	}

	const carry = $derived(buildQuery(filterQuery(usable)));

	function say(text: string, undo?: number[]) {
		note = { text, undo: undo?.length ? undo : undefined };
		actionError = null;
	}

	/** Read the list, the counts and the folders again, keeping what is shown until then. */
	function changed() {
		version += 1;
		seriesBooks.clear();
		void refreshFolders();
		if (view !== 'books') return;
		generation += 1;
		loadingMore = false;
		void load(usable, here.q, sortValue, 0);
	}

	async function undo(ids: number[]) {
		note = null;
		actionError = null;
		const done = await unhideMany(ids);
		if (done.done.length > 0) changed();
		if (done.error === undefined) {
			say(t('common.shownMany', { count: sum(done.results) }));
		} else {
			// What is left can be tried again.
			say(
				t('common.hiddenMany', { count: ids.length - done.done.length }),
				ids.slice(done.done.length)
			);
			actionError = t('web.library.partly', {
				done: done.done.length,
				total: ids.length,
				error: errorMessage(done.error)
			});
		}
	}

	function reload() {
		generation += 1;
		entries = [];
		total = 0;
		workTotal = 0;
		loading = true;
		loadingMore = false;
		void load(usable, here.q, sortValue, 0);
	}

	// A new filter starts a new list.
	$effect(() => {
		void [listKey, organise, view];
		untrack(() => {
			// Back/forward changed the URL: show it in the box, unless the user is typing there.
			if (searchInput !== document.activeElement && searchText.trim() !== here.q)
				searchText = here.q;
			// "Undo" stays: it is about what was done, not about this list.
			if (!note?.undo) note = null;
			actionError = null;
			seriesBooks.clear();
			if (view === 'books') reload();
		});
	});

	// Folders are needed by the "Add to folder" dialogs: ask once the server is known to have them.
	$effect(() => {
		if (organise) void loadFolders();
	});

	function loadMore() {
		if (loading || loadingMore || !hasMore) return;
		loadingMore = true;
		void load(usable, here.q, sortValue, entries.length);
	}

	function navigate(patch: Partial<ViewState>) {
		replace(hrefOf({ ...here, ...patch }, filters));
	}

	function onSearchInput() {
		clearTimeout(debounce);
		debounce = setTimeout(() => navigate({ q: searchText }), SEARCH_DELAY_MS);
	}

	/** Use these filters until the app is closed (or others are applied). */
	function apply(chosen: LibraryFilters, patch: Partial<ViewState> = {}) {
		applied.filters = chosen;
		dialogOpen = false;
		replace(hrefOf({ ...here, ...patch }, chosen));
	}

	function applyAsDefault(chosen: LibraryFilters) {
		void makeDefault(chosen);
		apply(chosen);
	}

	function clearSearch() {
		searchText = '';
		navigate({ q: '' });
	}

	function saveSmart(chosen: LibraryFilters) {
		dialogOpen = false;
		smartFilter = filtersJson(chosen) ?? undefined;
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
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.library') })}</title>
</svelte:head>

<h1 class="visually-hidden">{t('common.library')}</h1>

<div class="head">
	<div class="top">
		<!-- Not a form: the ⋮ menu in it opens dialogs that have one. -->
		<div class="search" role="search">
			<label class="visually-hidden" for="search">
				{view === 'folders' ? t('web.library.searchFolders') : t('web.library.searchLabel')}
			</label>
			<input
				id="search"
				type="search"
				placeholder={view === 'folders'
					? t('web.library.searchFoldersPlaceholder')
					: t('web.library.searchPlaceholder')}
				autocomplete="off"
				bind:this={searchInput}
				bind:value={searchText}
				oninput={onSearchInput}
			/>
			{#if view === 'books' && !loading && !error}
				<span class="count muted" role="status">{t('common.books', { count: workTotal })}</span>
			{/if}
			{#if organise && view === 'books'}
				<SelectionMenu
					{selection}
					query={selectQuery}
					total={selectionTotal}
					{listKey}
					onnote={say}
					onerror={(text) => (actionError = text)}
					onchanged={changed}
				/>
			{/if}
		</div>

		<div class="bar">
			<LibraryTabs active={view} {hrefs} folders={organise} />
			{#if organise}
				<button
					class="btn secondary small"
					type="button"
					aria-haspopup="dialog"
					onclick={openDialog}
				>
					{count > 0 ? t('web.library.filterCount', { count }) : t('web.library.filter')}
				</button>
				{#if view === 'books'}
					<SortMenu
						fields={WORK_SORTS}
						{sort}
						onchoose={(value) => navigate({ sort: value })}
						ondefault={(value) => void chooseLibrarySort(value)}
						isDefault={sortText(sort) === (defaultSort() ?? 'title')}
					/>
				{/if}
			{/if}
		</div>

		{#if selection.active && view === 'books'}
			<div class="selection" role="region" aria-label={t('web.library.selection')}>
				<span role="status">{t('common.selected', { count: selection.ids.size })}</span>
				<button
					class="btn secondary small"
					type="button"
					aria-label={t('web.library.doneSelecting')}
					title={t('web.library.doneSelecting')}
					onclick={() => selection.stop()}
				>
					<span aria-hidden="true">✕</span>
				</button>
			</div>
		{/if}
	</div>
</div>

{#if organise && (count > 0 || defaultDiffers)}
	<p class="applied" data-testid="active-filters">
		<span class="names">{count > 0 ? labels.join(', ') : t('web.library.noFilters')}</span>
		{#if count > 0}
			<span aria-hidden="true">·</span>
			<button class="link" type="button" onclick={() => apply(emptyFilters())}>
				{t('common.clear')}
			</button>
		{/if}
		{#if defaultDiffers && fallback}
			<span aria-hidden="true">·</span>
			<button class="link" type="button" onclick={() => apply(fallback)}>
				{t('web.library.backToDefault')}
			</button>
		{/if}
	</p>
{/if}

{#if view === 'books' && !filtered}
	{#key version}<ContinueRow />{/key}
{/if}

{#if actionError}<p class="alert" role="alert">{actionError}</p>{/if}
{#if note}
	<div class="alert ok note">
		<span role="status">{note.text}</span>
		{#if note.undo}
			<button
				class="btn secondary small"
				type="button"
				onclick={() => note?.undo && void undo(note.undo)}
			>
				{t('common.undo')}
			</button>
		{/if}
	</div>
{/if}

{#if view === 'folders'}
	{#if organise}<FoldersView filter={here} filters={usable} {libraries} />{/if}
{:else if error}
	<p class="alert" role="alert">{error}</p>
	<p><button class="btn secondary" onclick={reload}>{t('common.retry')}</button></p>
{:else}
	{#if loading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if entries.length === 0}
		<div class="card empty" data-testid="empty">
			{#if filtered}
				<h2>{t('web.library.noMatches')}</h2>
				<p class="muted">{t('web.library.noMatchesBody')}</p>
				{#if count > 0}
					<button class="btn secondary" onclick={() => apply(emptyFilters())}>
						{here.q === '' ? t('common.clearFilter') : t('web.library.searchUnfiltered')}
					</button>
				{:else}
					<button class="btn secondary" onclick={clearSearch}>{t('common.clearSearch')}</button>
				{/if}
			{:else if isAdmin}
				<h2>{t('web.library.emptyAdminTitle')}</h2>
				<p class="muted">{t('web.library.emptyAdminBody')}</p>
				<a class="btn" href={resolve('/admin')}>{t('web.library.addLibrary')}</a>
			{:else}
				<h2>{t('web.library.emptyTitle')}</h2>
				<p class="muted">{t('web.library.emptyBody')}</p>
			{/if}
		</div>
	{:else}
		{#snippet seriesCard(series: SeriesSummary)}
			<SeriesCard
				{series}
				count={seriesCountText(series, usable, here.q !== '')}
				{carry}
				selecting={selection.active}
				{...picked(series)}
				onpick={organise ? (on, range) => pickCard(`s${series.id}`, on, range) : undefined}
			/>
		{/snippet}
		<WorkGrid
			{works}
			{entries}
			{seriesCard}
			{total}
			onpickwork={(work, on, range) => pickCard(`w${work.id}`, on, range)}
			showHidden={usable.showHidden}
			menu={organise}
			selection={organise ? selection : undefined}
			onchange={(list) => {
				workTotal -= works.length - list.works.length;
				entries = withWorks(entries, list.works);
				total = list.total;
				seriesBooks.clear();
			}}
			onnote={(text) => say(text)}
			onerror={(text) => (actionError = text)}
		/>
		<div bind:this={sentinel} class="sentinel">
			{#if loadingMore}
				<p class="muted" role="status">{t('common.loadingMore')}</p>
			{:else if hasMore}
				<button class="btn secondary" onclick={loadMore}>{t('common.loadMore')}</button>
			{/if}
		</div>
	{/if}
{/if}

{#if dialogOpen}
	<FilterDialog
		initial={usable}
		{libraries}
		{genres}
		{languages}
		onchange={(chosen) => void countFacets(chosen)}
		ageRatings={ageRatings(session.info)}
		{toReview}
		onapply={(chosen) => apply(chosen)}
		ondefault={applyAsDefault}
		onsmart={saveSmart}
		onclose={() => (dialogOpen = false)}
	/>
{/if}

{#if smartFilter !== undefined}
	<FolderDialog
		presetKind="smart"
		presetFilter={smartFilter}
		{libraries}
		ageRatings={ageRatings(session.info)}
		onclose={() => (smartFilter = undefined)}
		onsaved={(saved) => say(t('web.library.savedSmart', { name: saved.name }))}
	/>
{/if}

<style>
	/* Search, the view switch and the Filter button stay at the top. */
	.head {
		position: sticky;
		top: var(--header-h, 0px);
		z-index: 8;
		margin-bottom: 1rem;
		background: var(--bg);
	}

	.top {
		display: grid;
		gap: 0.5rem;
		padding-bottom: 0.5rem;
	}

	.search {
		display: flex;
		gap: 0.75rem;
		align-items: center;
		width: 100%;
		padding-top: 0.5rem;
	}

	.search input {
		flex: 1 1 14rem;
	}

	.count {
		font-size: 0.9rem;
		white-space: nowrap;
	}

	.bar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
	}

	.applied {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
		margin: 0 0 1rem;
		font-size: var(--text-sm);
	}

	.names {
		overflow-wrap: anywhere;
	}

	.link {
		border: 0;
		background: none;
		padding: 0;
		color: var(--accent);
		cursor: pointer;
	}

	.selection {
		display: flex;
		gap: 0.75rem;
		align-items: center;
		justify-content: space-between;
		padding: 0.3rem 0.75rem;
		background: var(--accent-soft);
		border-radius: var(--radius-sm);
		font-weight: var(--weight-bold);
	}

	.note {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		align-items: center;
		justify-content: space-between;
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
