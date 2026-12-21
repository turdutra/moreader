<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { listLibrarySummaries, type LibrarySummary } from '../lib/api/libraries';
	import { ageRatings, hideWorks, type OrganisedWork } from '../lib/api/organise';
	import { listWorks } from '../lib/api/works';
	import AddToFolderDialog from '../lib/components/AddToFolderDialog.svelte';
	import ContinueRow from '../lib/components/ContinueRow.svelte';
	import FilterBuilder, { type BuilderState } from '../lib/components/FilterBuilder.svelte';
	import FolderDialog from '../lib/components/FolderDialog.svelte';
	import LibraryTabs from '../lib/components/LibraryTabs.svelte';
	import FoldersView from '../lib/components/library/FoldersView.svelte';
	import SeriesView from '../lib/components/library/SeriesView.svelte';
	import Menu from '../lib/components/Menu.svelte';
	import WorkGrid from '../lib/components/WorkGrid.svelte';
	import { errorMessage } from '../lib/format';
	import { t, type MessageKey } from '../lib/i18n/index.svelte';
	import {
		describeCondition,
		kindName,
		parseFilterText,
		withNeedsReview
	} from '../lib/organise/filter';
	import { loadFolders, organisationOn } from '../lib/organise/folders.svelte';
	import { afterHiddenChange } from '../lib/organise/hidden';
	import { session } from '../lib/session.svelte';
	import {
		chipFilter,
		loadLastView,
		parseViewState,
		saveLastView,
		scrolled,
		viewHref,
		viewMemory,
		VIEWS,
		type LibraryView,
		type ViewState
	} from '../lib/library/view';
	import type { ChipKind, LibraryFilter } from '../lib/url';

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

	// The view and the filter live in the URL (?view=&q=&kind=&library=&filter=&sort=&hidden=) so
	// they survive reloads and can be shared. Each view remembers its own while the app runs.
	const filter = $derived(parseViewState(page.url.searchParams));
	const view = $derived(filter.view);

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

	$effect(() => {
		const current = filter;
		untrack(() => {
			if (startView !== 'books' && viewMemory.last === null) {
				viewMemory.remember({ view: startView, q: '', kind: null, library: null });
				// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
				void goto(viewMemory.href(startView), { replace: true, reset: false });
				return;
			}
			viewMemory.remember(current);
			saveLastView(storage(), current.view);
		});
	});

	const hrefs = $derived(
		Object.fromEntries(
			VIEWS.map((v) => [v, v === filter.view ? viewHref(filter) : viewMemory.href(v)])
		) as Record<LibraryView, string>
	);

	// The chips row hides while scrolling down and returns when scrolling up.
	let scroll = { y: 0, hidden: false };
	let chipsHidden = $state(false);
	function onScroll() {
		scroll = scrolled(scroll, window.scrollY);
		chipsHidden = scroll.hidden;
	}

	const CHIPS = [
		{ kind: 'ebook', label: 'common.ebooks' },
		{ kind: 'audio', label: 'common.audiobooks' },
		{ kind: 'comic', label: 'common.comicsAndManga' }
	] as const;
	/** Folders, hiding and custom filters exist on this server (an older one has none of it). */
	const organise = $derived(organisationOn());

	let searchText = $state(untrack(() => filter.q));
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
	/** Those who may identify books: only the ones whose metadata needs a person. */
	const reviewOnly = $derived(mayIdentify && organise && filter.review === true);
	const filtered = $derived(
		filter.q !== '' ||
			filter.kind !== null ||
			filter.library !== null ||
			filter.filter !== null ||
			reviewOnly
	);

	// How many books need review, for the switch (shown only when there are some). A
	// failure just hides it.
	let toReview = $state(0);
	$effect(() => {
		if (!mayIdentify || !organise) return;
		void works.length; // after an action or a reload, count again
		listWorks({ filter: withNeedsReview(null, true), limit: 1 }).then(
			(page) => (toReview = page.total),
			() => {}
		);
	});

	// The library filter only makes sense with several libraries. A failure just hides it.
	let libraries = $state<LibrarySummary[]>([]);
	onMount(() => {
		listLibrarySummaries().then(
			(list) => (libraries = list),
			() => {}
		);
	});

	// The filter panel, selecting and the dialogs.
	let panelOpen = $state(false);
	let builder = $state<BuilderState>({ json: null, valid: true, matches: null });
	let selectMode = $state(false);
	const selected = new SvelteSet<number>();
	let addingSelected = $state(false);
	let savingSmart = $state(false);

	/** The libraries I did not untick in Settings. */
	const shownLibraries = $derived(libraries.filter((l) => !l.hidden));

	const appliedFilter = $derived.by(() => {
		if (!filter.filter) return null;
		const parsed = parseFilterText(filter.filter);
		return {
			text: filter.filter,
			parts: parsed.model
				? parsed.model.conditions.map((c) =>
						describeCondition(c, {
							library: (id) => libraries.find((l) => l.id === id)?.name ?? `#${id}`
						})
					)
				: [],
			match: parsed.model ? parsed.model.match : 'all'
		};
	});
	const appliedJson = $derived.by((): unknown | null => {
		if (!filter.filter) return null;
		try {
			return JSON.parse(filter.filter);
		} catch {
			return null;
		}
	});

	/** The chips and the custom filter as one filter (none on a server without filters). */
	function booksFilter(f: LibraryFilter): string | undefined {
		const custom = withNeedsReview(f.filter ?? null, mayIdentify && f.review === true);
		const all = chipFilter({ kind: f.kind, filter: custom });
		return all === null ? undefined : JSON.stringify(all);
	}

	async function load(f: LibraryFilter, enabled: boolean, offset: number) {
		const mine = generation;
		try {
			const result = await listWorks({
				q: f.q,
				kind: enabled || f.kind === 'ebook' ? undefined : (f.kind ?? undefined),
				libraryId: f.library ?? undefined,
				filter: enabled ? booksFilter(f) : undefined,
				sort: enabled ? (f.sort ?? undefined) : undefined,
				includeHidden: enabled && f.hidden === true,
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
		void load(filter, organise, 0);
	}

	// A new filter starts a new list.
	$effect(() => {
		const { view: showing, q, kind, library, filter: custom, sort, hidden, review } = filter;
		const enabled = organise; // all of them are dependencies
		untrack(() => {
			// Back/forward changed the URL: show it in the box, unless the user is typing there.
			if (searchInput !== document.activeElement && searchText.trim() !== q) searchText = q;
			void [kind, library, custom, sort, hidden, review, enabled];
			selected.clear();
			selectMode = false;
			note = null;
			actionError = null;
			if (showing === 'books') reload();
		});
	});

	// Folders are needed by the "Add to folder" dialogs: ask once the server is known to have them.
	$effect(() => {
		if (organise) void loadFolders();
	});

	function loadMore() {
		if (loading || loadingMore || !hasMore) return;
		loadingMore = true;
		void load(filter, organise, works.length);
	}

	function navigate(patch: Partial<ViewState>) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(viewHref({ ...filter, ...patch }), { replace: true, reset: false });
	}

	function onSearchInput() {
		clearTimeout(debounce);
		debounce = setTimeout(() => navigate({ q: searchText }), SEARCH_DELAY_MS);
	}

	function toggleKind(kind: ChipKind) {
		navigate({ kind: filter.kind === kind ? null : kind });
	}

	const optionSections = $derived([
		{
			id: 'options',
			items: [
				{
					id: 'hidden',
					label: t('common.showHidden'),
					checked: filter.hidden === true,
					toggle: true
				},
				...(mayIdentify && (toReview > 0 || filter.review)
					? [
							{
								id: 'review',
								label: t('web.library.needsReviewCount', { count: toReview }),
								checked: filter.review === true,
								toggle: true
							}
						]
					: []),
				{
					id: 'select',
					label: selectMode ? t('web.library.doneSelecting') : t('web.library.select')
				}
			]
		}
	]);

	function chooseOption(id: string) {
		if (id === 'hidden') navigate({ hidden: filter.hidden !== true });
		else if (id === 'review') navigate({ review: filter.review !== true });
		else if (selectMode) stopSelecting();
		else selectMode = true;
	}

	function onLibraryChange(event: Event) {
		const value = (event.currentTarget as HTMLSelectElement).value;
		navigate({ library: value === '' ? null : Number(value) });
	}

	function onSortChange(event: Event) {
		const value = (event.currentTarget as HTMLSelectElement).value;
		navigate({ sort: value === '' ? null : value });
	}

	function clearFilter() {
		searchText = '';
		navigate({ q: '', kind: null, library: null, filter: null, review: false });
	}

	function applyBuilder() {
		const json = builder.json;
		navigate({ filter: json === null ? null : JSON.stringify(json) });
		panelOpen = false;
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
			({ works, total } = afterHiddenChange({ works, total }, ids, true, filter.hidden === true));
			note = t('web.library.hiddenNote', { count: ids.length });
			selected.clear();
		} catch (e) {
			actionError = errorMessage(e);
		}
	}
</script>

<svelte:window onscroll={onScroll} />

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

		<LibraryTabs active={view} {hrefs} folders={organise} />
	</div>

	<div class={['chips', { away: chipsHidden && !panelOpen }]} data-testid="chips">
		{#each CHIPS as chip (chip.kind)}
			<button
				class="chip-button"
				type="button"
				aria-pressed={filter.kind === chip.kind}
				onclick={() => toggleKind(chip.kind)}
			>
				{t(chip.label)}
			</button>
		{/each}
		{#if filter.kind && !CHIPS.some((c) => c.kind === filter.kind)}
			<button
				class="chip-button"
				type="button"
				aria-pressed="true"
				onclick={() => toggleKind(filter.kind!)}
			>
				{kindName(filter.kind)}
			</button>
		{/if}
		{#if shownLibraries.length > 1}
			<label class="visually-hidden" for="library">{t('common.library')}</label>
			<select id="library" value={filter.library ?? ''} onchange={onLibraryChange}>
				<option value="">{t('common.allLibraries')}</option>
				{#each shownLibraries as library (library.id)}
					<option value={library.id}>{library.name} ({library.work_count})</option>
				{/each}
			</select>
		{/if}
		{#if organise}
			{#if view === 'books'}
				<label class="visually-hidden" for="sort">{t('common.sort')}</label>
				<select id="sort" value={filter.sort ?? ''} onchange={onSortChange}>
					{#each SORTS as s (s.value)}
						<option value={s.value}>{t(s.label)}</option>
					{/each}
				</select>
			{/if}
			<button
				class="btn secondary small"
				type="button"
				aria-expanded={panelOpen}
				aria-controls="filter-panel"
				onclick={() => (panelOpen = !panelOpen)}
			>
				{appliedFilter
					? t('web.library.filtersCount', { count: appliedFilter.parts.length || 1 })
					: t('common.filters')}
			</button>
			{#if view === 'books'}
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

{#if view === 'books' && !filtered}<ContinueRow />{/if}

{#if organise && panelOpen}
	<section class="card panel" id="filter-panel" aria-label={t('common.filters')}>
		<FilterBuilder
			initial={appliedJson}
			{libraries}
			ageRatings={ageRatings(session.info)}
			onstate={(s) => (builder = s)}
		/>
		<div class="row">
			<button class="btn" type="button" disabled={!builder.valid} onclick={applyBuilder}>
				{t('common.apply')}
			</button>
			<button
				class="btn secondary"
				type="button"
				disabled={!builder.valid || builder.json === null}
				onclick={() => (savingSmart = true)}
			>
				{t('common.saveSmartFolder')}
			</button>
			<button class="btn secondary" type="button" onclick={() => (panelOpen = false)}>
				{t('common.close')}
			</button>
		</div>
	</section>
{:else if organise && appliedFilter}
	<p class="applied" data-testid="applied-filter">
		<span class="muted">
			{appliedFilter.match === 'any' ? t('web.library.matchingAny') : t('web.library.matchingAll')}
		</span>
		{#each appliedFilter.parts as part, i (i)}<span class="chip">{part}</span>{/each}
		{#if appliedFilter.parts.length === 0}<span class="chip">
				{t('web.library.customFilter')}
			</span>{/if}
		<button class="btn secondary small" type="button" onclick={() => (panelOpen = true)}>
			{t('common.edit')}
		</button>
		<button class="btn secondary small" type="button" onclick={() => (savingSmart = true)}>
			{t('common.saveSmartFolder')}
		</button>
		<button class="btn secondary small" type="button" onclick={() => navigate({ filter: null })}>
			{t('common.clearFilter')}
		</button>
	</p>
{/if}

{#if view === 'series'}
	<SeriesView {filter} onclear={clearFilter} />
{:else if view === 'folders'}
	{#if organise}<FoldersView {filter} {libraries} />{/if}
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
				<button class="btn secondary" onclick={clearFilter}>{t('common.clearSearch')}</button>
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
			showHidden={filter.hidden === true}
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

{#if savingSmart}
	<FolderDialog
		presetKind="smart"
		presetFilter={chipFilter({
			kind: filter.kind,
			filter: (panelOpen ? builder.json : appliedJson)
				? JSON.stringify(panelOpen ? builder.json : appliedJson)
				: null
		})}
		{libraries}
		ageRatings={ageRatings(session.info)}
		onclose={() => (savingSmart = false)}
		onsaved={(saved) => (note = t('web.library.savedSmart', { name: saved.name }))}
	/>
{/if}

<style>
	/* Search, the view switch and the chips stay at the top; the chips slide away on the way
	   down. */
	.head {
		position: sticky;
		top: var(--header-h, 0px);
		z-index: 8;
		margin-bottom: 1rem;
		/* The space the chips leave when they are away lets the books through. */
		pointer-events: none;
	}

	.top,
	.chips {
		position: relative;
		background: var(--bg);
		pointer-events: auto;
	}

	/* Above the chips, which slide away behind it. */
	.top {
		z-index: 1;
		display: grid;
		justify-items: start;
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

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
		width: 100%;
		padding-bottom: 0.5rem;
		transition:
			transform var(--duration-fast) var(--ease),
			opacity var(--duration-fast) var(--ease);
	}

	/* Out of sight, not out of reach: the keyboard still gets there, and that brings it back. */
	.chips.away:not(:focus-within) {
		transform: translateY(-100%);
		opacity: 0;
		pointer-events: none;
	}

	.chips select {
		max-width: 100%;
		padding-block: 0.3rem;
	}

	.chip-button {
		padding: 0.25rem 0.8rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		background: var(--surface);
		color: var(--text);
		font-size: var(--text-sm);
		cursor: pointer;
	}

	.chip-button[aria-pressed='true'] {
		background: var(--accent);
		border-color: var(--accent);
		color: var(--accent-text);
	}

	.panel {
		display: grid;
		gap: 1rem;
	}

	.applied {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
		margin: 0 0 1rem;
	}

	.chip {
		padding: 0.1rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-pill);
		background: var(--surface);
		font-size: 0.85rem;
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
