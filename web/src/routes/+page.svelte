<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { listLibrarySummaries, type LibrarySummary } from '../lib/api/libraries';
	import { ageRatings, hideWorks, type OrganisedWork } from '../lib/api/organise';
	import { getFacets, listWorks } from '../lib/api/works';
	import AddToFolderDialog from '../lib/components/AddToFolderDialog.svelte';
	import ContinueRow from '../lib/components/ContinueRow.svelte';
	import FilterDialog from '../lib/components/library/FilterDialog.svelte';
	import FolderDialog from '../lib/components/FolderDialog.svelte';
	import LibraryTabs from '../lib/components/LibraryTabs.svelte';
	import FoldersView from '../lib/components/library/FoldersView.svelte';
	import SeriesView from '../lib/components/library/SeriesView.svelte';
	import Menu from '../lib/components/Menu.svelte';
	import WorkGrid from '../lib/components/WorkGrid.svelte';
	import { errorMessage } from '../lib/format';
	import { t, type MessageKey } from '../lib/i18n/index.svelte';
	import { loadFolders, organisationOn } from '../lib/organise/folders.svelte';
	import { afterHiddenChange } from '../lib/organise/hidden';
	import { session } from '../lib/session.svelte';
	import {
		applied,
		currentFilters,
		defaultFilters,
		makeDefault
	} from '../lib/library/applied.svelte';
	import {
		emptyFilters,
		filterCount,
		filtersJson,
		filtersText,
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
	import { withNeedsReview } from '../lib/organise/filter';

	const PAGE_SIZE = 48;
	const SEARCH_DELAY_MS = 300;

	const SORTS = [
		{ value: '', label: 'web.library.sorts.titleAz' },
		{ value: '-title', label: 'web.library.sorts.titleZa' },
		{ value: 'added', label: 'web.library.sorts.newest' },
		{ value: '-added', label: 'web.library.sorts.oldest' },
		{ value: 'series', label: 'web.library.sorts.series' },
		{ value: 'rating', label: 'web.library.sorts.rating' },
		{ value: 'last_read', label: 'web.library.sorts.lastRead' }
	] as const satisfies readonly { value: string; label: MessageKey }[];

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

	let works = $state<OrganisedWork[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);
	let actionError = $state<string | null>(null);
	let generation = 0; // answers of an older filter are dropped

	const hasMore = $derived(works.length < total);
	const isAdmin = $derived(session.user?.role === 'admin');
	const mayIdentify = $derived(session.user?.can_identify === true);
	/** "Needs review" is only for those who may identify. */
	const usable = $derived<LibraryFilters>(
		mayIdentify ? filters : { ...filters, needsReview: false }
	);
	const count = $derived(organise ? filterCount(usable) : 0);
	const filtered = $derived(here.q !== '' || count > 0);
	/** What the list depends on: another value means another list. */
	const listKey = $derived(
		JSON.stringify([here.q, here.sort, filtersText(usable), usable.showHidden])
	);

	// The library filter only makes sense with several libraries. A failure just hides it.
	let libraries = $state<LibrarySummary[]>([]);
	onMount(() => {
		listLibrarySummaries().then(
			(list) => (libraries = list),
			() => {}
		);
	});
	/** The libraries I did not untick in Settings. */
	const shownLibraries = $derived(libraries.filter((l) => !l.hidden));
	const libraryName = (id: number) => libraries.find((l) => l.id === id)?.name ?? `#${id}`;

	const labels = $derived(filterLabels(usable, libraryName));
	const defaultDiffers = $derived(fallback !== null && !sameFilters(fallback, filters));

	// The filter dialog, selecting and the other dialogs.
	let dialogOpen = $state(false);
	/** How many books need review, for the choice in the dialog (null: not offered). */
	let toReview = $state<number | null>(null);
	let selectMode = $state(false);
	const selected = new SvelteSet<number>();
	let addingSelected = $state(false);
	/** The filter a new smart folder starts with. */
	let smartFilter = $state.raw<unknown>(undefined);

	// The choices of the dialog. A group is counted without its own condition, so that another of
	// its choices can still be added.
	let genres = $state<{ slug: string; count: number }[]>([]);
	let languages = $state<string[]>([]);
	let asked = 0;

	async function countFacets(chosen: LibraryFilters) {
		const mine = ++asked;
		const count = (without: LibraryFilters) =>
			getFacets({
				q: here.q,
				// The builder's conditions as applied: ones still being written may not be a filter yet.
				filter: filtersText({ ...without, custom: usable.custom }),
				includeHidden: chosen.showHidden
			});
		try {
			const [g, l] = await Promise.all([
				count({ ...chosen, genres: [] }),
				count({ ...chosen, languages: [] })
			]);
			if (mine !== asked) return;
			genres = g.genres;
			languages = l.languages.map((row) => row.code);
		} catch {
			// The dialog still has what is chosen.
		}
	}

	function openDialog() {
		dialogOpen = true;
		if (!mayIdentify) return;
		listWorks({ filter: withNeedsReview(null, true), limit: 1 }).then(
			(found) => (toReview = found.total > 0 || usable.needsReview ? found.total : null),
			() => {}
		);
	}

	async function load(chosen: LibraryFilters, q: string, sort: string | null, offset: number) {
		const mine = generation;
		try {
			const result = await listWorks({
				q,
				filter: organise ? filtersText(chosen) : undefined,
				sort: organise ? (sort ?? undefined) : undefined,
				includeHidden: organise && chosen.showHidden,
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
		void load(usable, here.q, here.sort, 0);
	}

	// A new filter starts a new list.
	$effect(() => {
		void [listKey, organise, view];
		untrack(() => {
			// Back/forward changed the URL: show it in the box, unless the user is typing there.
			if (searchInput !== document.activeElement && searchText.trim() !== here.q)
				searchText = here.q;
			selected.clear();
			selectMode = false;
			note = null;
			actionError = null;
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
		void load(usable, here.q, here.sort, works.length);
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

	function onSortChange(event: Event) {
		const value = (event.currentTarget as HTMLSelectElement).value;
		navigate({ sort: value === '' ? null : value });
	}

	const optionSections = $derived([
		{
			id: 'options',
			items: [
				{
					id: 'select',
					label: selectMode ? t('web.library.doneSelecting') : t('web.library.select')
				}
			]
		}
	]);

	function chooseOption() {
		if (selectMode) stopSelecting();
		else selectMode = true;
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

	// --- selecting ---

	function pick(work: OrganisedWork, on: boolean) {
		if (on) selected.add(work.id);
		else selected.delete(work.id);
	}

	function stopSelecting() {
		selectMode = false;
		selected.clear();
	}

	async function hideSelected() {
		const ids = [...selected];
		if (ids.length === 0) return;
		try {
			await hideWorks(ids);
			({ works, total } = afterHiddenChange({ works, total }, ids, true, usable.showHidden));
			note = t('web.library.hiddenNote', { count: ids.length });
			selected.clear();
		} catch (e) {
			actionError = errorMessage(e);
		}
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.library') })}</title>
</svelte:head>

<h1 class="visually-hidden">{t('common.library')}</h1>

<div class="head">
	<div class="top">
		<form class="search" role="search" onsubmit={(e) => e.preventDefault()}>
			<label class="visually-hidden" for="search">
				{view === 'series'
					? t('common.searchSeries')
					: view === 'folders'
						? t('web.library.searchFolders')
						: t('web.library.searchLabel')}
			</label>
			<input
				id="search"
				type="search"
				placeholder={view === 'series'
					? t('common.searchSeriesPlaceholder')
					: view === 'folders'
						? t('web.library.searchFoldersPlaceholder')
						: t('web.library.searchPlaceholder')}
				autocomplete="off"
				bind:this={searchInput}
				bind:value={searchText}
				oninput={onSearchInput}
			/>
			{#if view === 'books' && !loading && !error}
				<span class="count muted" role="status">{t('common.books', { count: total })}</span>
			{/if}
		</form>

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
					<label class="visually-hidden" for="sort">{t('common.sort')}</label>
					<select id="sort" value={here.sort ?? ''} onchange={onSortChange}>
						{#each SORTS as s (s.value)}
							<option value={s.value}>{t(s.label)}</option>
						{/each}
					</select>
					<Menu
						label={t('web.library.viewOptions')}
						sections={optionSections}
						onselect={chooseOption}
						buttonClass="btn secondary small"
						end
					>
						{#snippet icon()}<span aria-hidden="true">⋯</span>{/snippet}
					</Menu>
				{/if}
			{/if}
		</div>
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

{#if view === 'books' && !filtered}<ContinueRow />{/if}

{#if view === 'series'}
	<SeriesView
		filter={here}
		filters={usable}
		onclearsearch={clearSearch}
		onclearfilters={() => apply(emptyFilters())}
	/>
{:else if view === 'folders'}
	{#if organise}<FoldersView filter={here} filters={usable} {libraries} />{/if}
{:else if error}
	<p class="alert" role="alert">{error}</p>
	<p><button class="btn secondary" onclick={reload}>{t('common.retry')}</button></p>
{:else}
	{#if actionError}<p class="alert" role="alert">{actionError}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}
	{#if loading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if works.length === 0}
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
		<WorkGrid
			{works}
			{total}
			showHidden={usable.showHidden}
			menu={organise}
			{selectMode}
			{selected}
			onselect={pick}
			onchange={(list) => {
				works = list.works;
				total = list.total;
			}}
			onnote={(text) => {
				note = text;
				actionError = null;
			}}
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

{#if selectMode}
	<div class="bulk" role="region" aria-label={t('web.library.selectedBooks')}>
		<span role="status">{t('common.selected', { count: selected.size })}</span>
		<button
			class="btn small"
			type="button"
			disabled={selected.size === 0}
			onclick={() => (addingSelected = true)}
		>
			{t('common.addToFolder')}
		</button>
		<button
			class="btn secondary small"
			type="button"
			disabled={selected.size === 0}
			onclick={hideSelected}
		>
			{t('web.library.hide')}
		</button>
		<button
			class="btn secondary small"
			type="button"
			onclick={() => works.forEach((w) => selected.add(w.id))}
		>
			{t('common.selectAll')}
		</button>
		<button class="btn secondary small" type="button" onclick={stopSelecting}>
			{t('common.done')}
		</button>
	</div>
{/if}

{#if addingSelected}
	<AddToFolderDialog
		workIds={[...selected]}
		what={t('common.books', { count: selected.size })}
		onclose={() => (addingSelected = false)}
		ondone={(message) => {
			note = message;
			stopSelecting();
		}}
	/>
{/if}

{#if dialogOpen}
	<FilterDialog
		initial={usable}
		libraries={shownLibraries}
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
		onsaved={(saved) => (note = t('web.library.savedSmart', { name: saved.name }))}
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

	.bar select {
		max-width: 100%;
		padding-block: 0.3rem;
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

	.bulk {
		position: sticky;
		bottom: 0.75rem;
		z-index: 6;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		align-items: center;
		margin-top: 1rem;
		padding: 0.6rem 0.9rem;
		background: var(--surface-raised);
		border: 1px solid var(--border-strong);
		border-radius: var(--radius);
		box-shadow: var(--shadow-lg);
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
