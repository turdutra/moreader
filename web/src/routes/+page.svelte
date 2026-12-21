<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { listLibrarySummaries, type LibrarySummary } from '../lib/api/libraries';
	import { ageRatings, hideWorks, type OrganisedWork } from '../lib/api/organise';
	import { listWorks, type ItemKind } from '../lib/api/works';
	import AddToFolderDialog from '../lib/components/AddToFolderDialog.svelte';
	import ContinueRow from '../lib/components/ContinueRow.svelte';
	import FilterBuilder, { type BuilderState } from '../lib/components/FilterBuilder.svelte';
	import FolderDialog from '../lib/components/FolderDialog.svelte';
	import LibraryTabs from '../lib/components/LibraryTabs.svelte';
	import WorkGrid from '../lib/components/WorkGrid.svelte';
	import { errorMessage } from '../lib/format';
	import { t, type MessageKey } from '../lib/i18n/index.svelte';
	import { describeCondition, parseFilterText, withNeedsReview } from '../lib/organise/filter';
	import { loadFolders, organisationOn } from '../lib/organise/folders.svelte';
	import { afterHiddenChange } from '../lib/organise/hidden';
	import { session } from '../lib/session.svelte';
	import { libraryHref, parseLibraryFilter, type LibraryFilter } from '../lib/url';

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

	// The filter lives in the URL (?q=&kind=&library=&filter=&sort=&hidden=) so it survives reloads
	// and can be shared.
	const filter = $derived(parseLibraryFilter(page.url.searchParams));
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

	async function load(f: LibraryFilter, enabled: boolean, offset: number) {
		const mine = generation;
		try {
			const result = await listWorks({
				q: f.q,
				kind: f.kind ?? undefined,
				libraryId: f.library ?? undefined,
				filter: enabled
					? withNeedsReview(f.filter ?? null, mayIdentify && f.review === true)
					: undefined,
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
		const { q, kind, library, filter: custom, sort, hidden, review } = filter; // all are dependencies
		const enabled = organise;
		untrack(() => {
			// Back/forward changed the URL: show it in the box, unless the user is typing there.
			if (searchInput !== document.activeElement && searchText.trim() !== q) searchText = q;
			void [kind, library, custom, sort, hidden, review, enabled];
			selected.clear();
			note = null;
			actionError = null;
			reload();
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

	function navigate(patch: Partial<LibraryFilter>) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(libraryHref({ ...filter, ...patch }), { replace: true, reset: false });
	}

	function onSearchInput() {
		clearTimeout(debounce);
		debounce = setTimeout(() => navigate({ q: searchText }), SEARCH_DELAY_MS);
	}

	function onKindChange(event: Event) {
		const value = (event.currentTarget as HTMLSelectElement).value;
		navigate({ kind: value === '' ? null : (value as ItemKind) });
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

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.library') })}</title>
</svelte:head>

<h1 class="visually-hidden">{t('common.library')}</h1>

{#if !filtered}<ContinueRow />{/if}

<LibraryTabs active="books" q={filter.q} library={filter.library} />

<form class="toolbar" role="search" onsubmit={(e) => e.preventDefault()}>
	<label class="visually-hidden" for="search">{t('web.library.searchLabel')}</label>
	<input
		id="search"
		type="search"
		placeholder={t('web.library.searchPlaceholder')}
		autocomplete="off"
		bind:this={searchInput}
		bind:value={searchText}
		oninput={onSearchInput}
	/>
	{#if shownLibraries.length > 1}
		<label class="visually-hidden" for="library">{t('common.library')}</label>
		<select id="library" value={filter.library ?? ''} onchange={onLibraryChange}>
			<option value="">{t('common.allLibraries')}</option>
			{#each shownLibraries as library (library.id)}
				<option value={library.id}>{library.name} ({library.work_count})</option>
			{/each}
		</select>
	{/if}
	<label class="visually-hidden" for="kind">{t('common.format')}</label>
	<select id="kind" value={filter.kind ?? ''} onchange={onKindChange}>
		<option value="">{t('common.allFormats')}</option>
		<option value="epub">EPUB</option>
		<option value="pdf">PDF</option>
		<option value="audio">{t('common.audiobooks')}</option>
		<option value="comic">{t('common.comicsAndManga')}</option>
		<option value="mobi">MOBI / AZW3</option>
		<option value="fb2">FB2</option>
	</select>
	{#if organise}
		<label class="visually-hidden" for="sort">{t('common.sort')}</label>
		<select id="sort" value={filter.sort ?? ''} onchange={onSortChange}>
			{#each SORTS as s (s.value)}
				<option value={s.value}>{t(s.label)}</option>
			{/each}
		</select>
		<label class="check">
			<input
				type="checkbox"
				checked={filter.hidden === true}
				onchange={(e) => navigate({ hidden: e.currentTarget.checked })}
			/>
			{t('common.showHidden')}
		</label>
		{#if mayIdentify && (toReview > 0 || filter.review)}
			<label class="check">
				<input
					type="checkbox"
					checked={filter.review === true}
					onchange={(e) => navigate({ review: e.currentTarget.checked })}
				/>
				{t('web.library.needsReviewCount', { count: toReview })}
			</label>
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
		<button
			class="btn secondary small"
			type="button"
			aria-pressed={selectMode}
			onclick={() => (selectMode ? stopSelecting() : (selectMode = true))}
		>
			{selectMode ? t('web.library.doneSelecting') : t('web.library.select')}
		</button>
	{/if}
	{#if !loading && !error}
		<span class="count muted" role="status">
			{t('common.books', { count: total })}
		</span>
	{/if}
</form>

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

{#if error}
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
		presetFilter={panelOpen ? builder.json : appliedJson}
		{libraries}
		ageRatings={ageRatings(session.info)}
		onclose={() => (savingSmart = false)}
		onsaved={(saved) => (note = t('web.library.savedSmart', { name: saved.name }))}
	/>
{/if}

<style>
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
		margin-bottom: 1.25rem;
	}

	.toolbar input[type='search'] {
		flex: 1 1 14rem;
	}

	.check {
		display: inline-flex;
		gap: 0.4rem;
		align-items: center;
	}

	.count {
		margin-left: auto;
		font-size: 0.9rem;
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
