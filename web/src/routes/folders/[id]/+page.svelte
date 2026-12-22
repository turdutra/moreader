<script lang="ts">
	// One folder: its books (grid with sort options; a reading list is numbered and can be
	// reordered), and for my own folders edit, move and delete.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { ApiError } from '../../../lib/api/client';
	import { listLibrarySummaries, type LibrarySummary } from '../../../lib/api/libraries';
	import {
		ageRatings,
		deleteCollection,
		getCollection,
		listCollectionWorks,
		removeCollectionWork,
		setCollectionOrder,
		type CollectionInfo,
		type OrganisedWork
	} from '../../../lib/api/organise';
	import Cover from '../../../lib/components/Cover.svelte';
	import FolderDialog from '../../../lib/components/FolderDialog.svelte';
	import AppliedChips from '../../../lib/components/library/AppliedChips.svelte';
	import MoveDialog from '../../../lib/components/MoveDialog.svelte';
	import WorkGrid from '../../../lib/components/WorkGrid.svelte';
	import { errorMessage, groupCredits, joinNames } from '../../../lib/format';
	import { t, type MessageKey } from '../../../lib/i18n/index.svelte';
	import { folderFilter, matchingWorks } from '../../../lib/library/counts';
	import { applied, currentFilters } from '../../../lib/library/applied.svelte';
	import { emptyFilters, filtersText, isEmpty } from '../../../lib/library/filters';
	import { listWorks } from '../../../lib/api/works';
	import { describeCondition, parseFilter } from '../../../lib/organise/filter';
	import { loadFolders, refreshFolders } from '../../../lib/organise/folders.svelte';
	import { canMoveBy, moveAnnouncement, moveItem, sameOrder } from '../../../lib/organise/reorder';
	import { session } from '../../../lib/session.svelte';

	const PAGE_SIZE = 48;
	/** A reading list is loaded whole (the server takes up to 500 ids to reorder). */
	const LIST_SIZE = 200;
	const LIST_CAP = 500;

	const SORTS: readonly { value: string; label: MessageKey }[] = [
		{ value: '', label: 'web.folder.defaultOrder' },
		{ value: 'title', label: 'web.library.sorts.titleAz' },
		{ value: '-title', label: 'web.library.sorts.titleZa' },
		{ value: 'author', label: 'common.author' },
		{ value: 'published', label: 'web.sort.published' },
		{ value: 'added', label: 'web.library.sorts.newest' },
		{ value: '-added', label: 'web.library.sorts.oldest' },
		{ value: 'series', label: 'web.library.sorts.series' },
		{ value: 'rating', label: 'web.library.sorts.rating' },
		{ value: 'last_read', label: 'web.library.sorts.lastRead' }
	];

	let folder = $state<CollectionInfo | null>(null);
	let works = $state<OrganisedWork[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let note = $state<string | null>(null);
	let sort = $state('');
	let showHidden = $state(false);
	let libraries = $state<LibrarySummary[]>([]);
	let editing = $state(false);
	let moving = $state(false);
	let confirmingDelete = $state(false);
	let busy = $state(false);
	let announce = $state('');
	let generation = 0;

	// The Library's filters carry over: only the matching books are listed (ADR 0023).
	const filters = $derived(currentFilters(page.url.searchParams));
	const narrowed = $derived(!isEmpty(filters) && filtersText(filters) !== undefined);

	const mine = $derived(folder?.mine === true);
	const smart = $derived(folder?.kind === 'smart');
	/** A reading list in its own order: numbered, with up and down buttons. */
	const listView = $derived(folder?.ordered === true && !smart && sort === '' && !narrowed);
	const hasMore = $derived(works.length < total);
	const filterText = $derived.by(() => {
		if (!folder || !smart || !folder.filter) return [];
		const parsed = parseFilter(folder.filter);
		if (!parsed.model) return [];
		return parsed.model.conditions.map((c) =>
			describeCondition(c, {
				library: (id) => libraries.find((l) => l.id === id)?.name ?? `#${id}`
			})
		);
	});
	const filterMatch = $derived.by(() => {
		const parsed = folder?.filter ? parseFilter(folder.filter) : null;
		return parsed?.model ? parsed.model.match : 'all';
	});

	onMount(() => {
		void loadFolders();
		listLibrarySummaries().then(
			(list) => (libraries = list),
			() => {}
		);
	});

	async function loadWorks(id: number, offset: number, mineGen: number) {
		try {
			const size = folder?.ordered && sort === '' ? LIST_SIZE : PAGE_SIZE;
			let result;
			if (folder && narrowed && !(folder.ordered && sort === '')) {
				result = await listWorks({
					filter: JSON.stringify(folderFilter(folder, filters)),
					sort: sort || undefined,
					includeHidden: showHidden,
					limit: size,
					offset
				});
			} else {
				result = await listCollectionWorks(id, {
					limit: size,
					offset,
					sort: sort || undefined,
					includeHidden: showHidden
				});
				// A reading list keeps its own order: the filters only take books out of it.
				if (folder && narrowed) {
					const found = await matchingWorks({
						filter: folderFilter(folder, filters),
						includeHidden: showHidden
					});
					const ids = new Set(found.map((w) => w.id));
					const items = result.items.filter((w) => ids.has(w.id));
					result = { ...result, items, total: items.length };
				}
			}
			if (mineGen !== generation) return;
			works = offset === 0 ? result.items : [...works, ...result.items];
			total = result.total;
			// A reading list is loaded whole, up to what the server can reorder.
			if (folder?.ordered && sort === '' && works.length < total && works.length < LIST_CAP) {
				await loadWorks(id, works.length, mineGen);
			}
		} catch (e) {
			if (mineGen !== generation) return;
			error = errorMessage(e);
		}
	}

	async function open(id: number) {
		const mineGen = ++generation;
		loading = true;
		error = null;
		notFound = false;
		note = null;
		confirmingDelete = false;
		works = [];
		total = 0;
		try {
			const found = await getCollection(id);
			if (mineGen !== generation) return;
			folder = found;
			await loadWorks(id, 0, mineGen);
		} catch (e) {
			if (mineGen !== generation) return;
			folder = null;
			if (e instanceof ApiError && e.status === 404) notFound = true;
			else error = errorMessage(e);
		} finally {
			if (mineGen === generation) loading = false;
		}
	}

	// A different folder starts fresh (and a different sort starts the list again).
	let lastId = 0;
	let lastChips = '';
	$effect(() => {
		const id = Number(page.params.id);
		const key = filtersText(filters) ?? '';
		if (!Number.isInteger(id) || id < 1) {
			notFound = true;
			loading = false;
			return;
		}
		if (id !== lastId) {
			lastId = id;
			lastChips = key;
			sort = '';
			showHidden = untrack(() => filters.showHidden);
			untrack(() => void open(id));
		} else if (key !== lastChips) {
			lastChips = key;
			untrack(() => void reloadWorks());
		}
	});

	async function reloadWorks() {
		if (!folder) return;
		const mineGen = ++generation;
		loading = true;
		error = null;
		works = [];
		await loadWorks(folder.id, 0, mineGen);
		if (mineGen === generation) loading = false;
	}

	async function more() {
		if (!folder || loadingMore || !hasMore) return;
		loadingMore = true;
		await loadWorks(folder.id, works.length, generation);
		loadingMore = false;
	}

	// --- reading list order ---

	async function reorder(from: number, to: number) {
		if (!folder || busy) return;
		const before = works;
		const next = moveItem(works, from, to);
		if (
			sameOrder(
				next.map((w) => w.id),
				before.map((w) => w.id)
			)
		)
			return;
		works = next;
		busy = true;
		error = null;
		try {
			await setCollectionOrder(
				folder.id,
				next.map((w) => w.id)
			);
			announce = moveAnnouncement(
				next[Math.min(Math.max(0, to), next.length - 1)].title,
				to,
				next.length
			);
		} catch (e) {
			works = before;
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	async function removeWork(work: OrganisedWork) {
		if (!folder) return;
		try {
			await removeCollectionWork(folder.id, work.id);
			works = works.filter((w) => w.id !== work.id);
			total = Math.max(0, total - 1);
			note = t('web.folder.gone', { title: work.title });
			void refreshFolders();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function destroy() {
		if (!folder) return;
		busy = true;
		try {
			await deleteCollection(folder.id);
			await refreshFolders();
			await goto(resolve('/folders'));
		} catch (e) {
			error = errorMessage(e);
			confirmingDelete = false;
		} finally {
			busy = false;
		}
	}

	function saved(updated: CollectionInfo) {
		const wasOrdered = folder?.ordered;
		folder = updated;
		if (wasOrdered !== updated.ordered) void reloadWorks();
	}

	function credit(work: OrganisedWork): string {
		const groups = groupCredits(work.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : work.authors);
	}
</script>

<svelte:head>
	<title
		>{t('web.pageTitle.suffix', { page: folder ? folder.name : t('common.folderTitle') })}</title
	>
</svelte:head>

{#if loading && !folder}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if notFound}
	<div class="card">
		<h1>{t('web.folder.notFound')}</h1>
		<p class="muted">{t('web.folder.notFoundBody')}</p>
		<a class="btn secondary" href={resolve('/folders')}>{t('web.folder.back')}</a>
	</div>
{:else if error && !folder}
	<p class="alert" role="alert">{error}</p>
{:else if folder}
	<header class="head">
		<div class="title">
			<h1>{folder.name}</h1>
			<p class="badges">
				{#if smart}<span class="badge">{t('web.folder.smartBadge')}</span>{/if}
				{#if folder.ordered}<span class="badge">{t('web.folder.listBadge')}</span>{/if}
				{#if folder.visibility === 'shared'}<span class="badge">
						{t('web.folder.sharedBadge')}
					</span>{/if}
				{#if !mine}<span class="muted">
						{t('web.folder.byOwner', { owner: folder.owner ?? t('web.tree.someone') })}
					</span>{/if}
			</p>
			{#if folder.description}<p class="description">{folder.description}</p>{/if}
		</div>
		{#if mine}
			<div class="row actions">
				<button class="btn secondary small" type="button" onclick={() => (editing = true)}>
					{t('common.edit')}
				</button>
				<button class="btn secondary small" type="button" onclick={() => (moving = true)}>
					{t('web.folder.moveTo')}
				</button>
				{#if confirmingDelete}
					<div
						class="row"
						role="group"
						aria-label={t('web.folder.confirmGroup', { name: folder.name })}
					>
						<span>{t('web.folder.confirmQuestion', { name: folder.name })}</span>
						<button class="btn danger small" type="button" disabled={busy} onclick={destroy}>
							{t('common.delete')}
						</button>
						<button
							class="btn secondary small"
							type="button"
							onclick={() => (confirmingDelete = false)}
						>
							{t('common.cancel')}
						</button>
					</div>
				{:else}
					<button
						class="btn secondary small"
						type="button"
						onclick={() => (confirmingDelete = true)}
					>
						{t('common.delete')}
					</button>
				{/if}
			</div>
		{/if}
	</header>

	{#if smart && filterText.length > 0}
		<p class="muted filter-line" data-testid="smart-filter">
			{filterMatch === 'any' ? t('web.folder.matchingAny') : t('web.folder.matchingAll')}
			{#each filterText as text, i (i)}
				<span class="chip locked" title={t('web.library.lockedRule')}>🔒 {text}</span>
			{/each}
		</p>
	{/if}

	<AppliedChips
		{filters}
		clearHref="{resolve('/folders/[id]', { id: String(folder.id) })}?filters=none"
		onclear={() => (applied.filters = emptyFilters())}
	/>

	<div class="toolbar">
		<label class="visually-hidden" for="folder-sort">{t('common.sort')}</label>
		<select id="folder-sort" bind:value={sort} onchange={() => void reloadWorks()}>
			{#each SORTS as s (s.value)}
				<option value={s.value}>
					{s.value === '' && folder.ordered ? t('web.folder.myOrder') : t(s.label)}
				</option>
			{/each}
		</select>
		{#if smart}
			<label class="check">
				<input type="checkbox" bind:checked={showHidden} onchange={() => void reloadWorks()} />
				{t('common.showHidden')}
			</label>
		{/if}
		{#if !loading}
			<span class="muted count" role="status">{t('common.books', { count: total })}</span>
		{/if}
	</div>

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}

	{#if loading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if works.length === 0}
		<div class="card empty">
			<h2>{t('web.folder.emptyTitle')}</h2>
			{#if smart}
				<p class="muted">{t('web.folder.emptySmart')}</p>
			{:else}
				<p class="muted">{t('web.folder.emptyFolder')}</p>
				<a class="btn secondary" href={resolve('/')}>{t('web.folder.openLibrary')}</a>
			{/if}
		</div>
	{:else if listView}
		<ol class="reading-list" aria-label={t('web.folder.readingOrder', { name: folder.name })}>
			{#each works as work, i (work.id)}
				<li>
					<span class="num" aria-hidden="true">{i + 1}</span>
					<a
						class="thumb"
						href={resolve('/works/[id]', { id: String(work.id) })}
						tabindex="-1"
						aria-hidden="true"
					>
						<Cover
							workId={work.id}
							title={work.title}
							hasCover={work.cover_url !== null && work.cover_url !== undefined}
						/>
					</a>
					<span class="what">
						<a href={resolve('/works/[id]', { id: String(work.id) })}>
							<span class="visually-hidden">{i + 1}. </span>{work.title}
						</a>
						{#if credit(work)}<span class="muted">{credit(work)}</span>{/if}
						{#if work.hidden}<span class="badge">{t('web.folder.hiddenBadge')}</span>{/if}
					</span>
					{#if mine}
						<span class="row buttons">
							<button
								class="btn secondary small"
								type="button"
								disabled={busy || !canMoveBy(works.length, i, -1)}
								aria-label={t('web.folder.moveUp', { title: work.title })}
								onclick={() => reorder(i, i - 1)}
							>
								↑
							</button>
							<button
								class="btn secondary small"
								type="button"
								disabled={busy || !canMoveBy(works.length, i, 1)}
								aria-label={t('web.folder.moveDown', { title: work.title })}
								onclick={() => reorder(i, i + 1)}
							>
								↓
							</button>
							<button class="btn secondary small" type="button" onclick={() => removeWork(work)}>
								{t('common.remove')}<span class="visually-hidden"> {work.title}</span>
							</button>
						</span>
					{/if}
				</li>
			{/each}
		</ol>
		<span class="visually-hidden" role="status" aria-live="polite">{announce}</span>
		{#if hasMore}
			<p class="muted">{t('web.folder.showingFirst', { shown: works.length, total })}</p>
		{/if}
	{:else}
		<WorkGrid
			{works}
			{total}
			showHidden={showHidden || !smart}
			menu={true}
			onremove={mine && !smart ? removeWork : undefined}
			onchange={(list) => {
				works = list.works;
				total = list.total;
			}}
			onnote={(text) => {
				note = text;
				error = null;
			}}
			onerror={(text) => (error = text)}
		/>
		{#if hasMore}
			<div class="more">
				{#if loadingMore}
					<p class="muted" role="status">{t('common.loadingMore')}</p>
				{:else}
					<button class="btn secondary" type="button" onclick={more}>{t('common.loadMore')}</button>
				{/if}
			</div>
		{/if}
	{/if}

	{#if editing}
		<FolderDialog
			{folder}
			{libraries}
			ageRatings={ageRatings(session.info)}
			onclose={() => (editing = false)}
			onsaved={saved}
		/>
	{/if}
	{#if moving}
		<MoveDialog {folder} onclose={() => (moving = false)} onmoved={(m) => (folder = m)} />
	{/if}
{/if}

<style>
	.head {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem 1.5rem;
		justify-content: space-between;
		align-items: start;
		margin-bottom: 1rem;
	}

	h1 {
		margin-bottom: 0.25rem;
		overflow-wrap: anywhere;
	}

	.badges {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
		margin: 0 0 0.5rem;
	}

	.badge {
		padding: 0 0.5rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		color: var(--muted);
		font-size: 0.72rem;
		font-weight: 600;
		text-transform: uppercase;
	}

	.description {
		max-width: 65ch;
		margin: 0;
		white-space: pre-line;
		overflow-wrap: anywhere;
	}

	.filter-line {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
	}

	.chip {
		padding: 0.1rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-pill);
		background: var(--surface);
		color: var(--text);
		font-size: 0.85rem;
	}

	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem 1rem;
		align-items: center;
		margin-bottom: 1rem;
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

	.empty {
		text-align: center;
		padding: 2.5rem 1rem;
	}

	.more {
		display: grid;
		justify-items: center;
		padding: 1.5rem 0;
	}

	.reading-list {
		display: grid;
		gap: 0.5rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.reading-list li {
		display: grid;
		grid-template-columns: 2rem 3.5rem 1fr auto;
		gap: 0.75rem;
		align-items: center;
		padding: 0.5rem 0.75rem;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	.num {
		font-variant-numeric: tabular-nums;
		font-weight: 700;
		color: var(--muted);
		text-align: right;
	}

	.what {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.buttons {
		justify-content: end;
	}

	@media (max-width: 36rem) {
		.reading-list li {
			grid-template-columns: 1.5rem 3rem 1fr;
		}

		.buttons {
			grid-column: 1 / -1;
			justify-content: start;
		}
	}
</style>
