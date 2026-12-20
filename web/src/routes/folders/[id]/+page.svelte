<script lang="ts">
	// One folder: its books (grid with sort options; a reading list is numbered and can be
	// reordered), and for my own folders edit, move and delete.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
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
	import MoveDialog from '../../../lib/components/MoveDialog.svelte';
	import WorkGrid from '../../../lib/components/WorkGrid.svelte';
	import { errorMessage, groupCredits, joinNames } from '../../../lib/format';
	import { describeCondition, parseFilter } from '../../../lib/organise/filter';
	import { loadFolders, refreshFolders } from '../../../lib/organise/folders.svelte';
	import { canMoveBy, moveAnnouncement, moveItem, sameOrder } from '../../../lib/organise/reorder';
	import { session } from '../../../lib/session.svelte';

	const PAGE_SIZE = 48;
	/** A reading list is loaded whole (the server takes up to 500 ids to reorder). */
	const LIST_SIZE = 200;
	const LIST_CAP = 500;

	const SORTS: readonly { value: string; label: string }[] = [
		{ value: '', label: 'Default order' },
		{ value: 'title', label: 'Title A to Z' },
		{ value: '-title', label: 'Title Z to A' },
		{ value: 'added', label: 'Newest first' },
		{ value: '-added', label: 'Oldest first' },
		{ value: 'series', label: 'Series order' },
		{ value: 'rating', label: 'My rating' },
		{ value: 'last_read', label: 'Last read' }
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

	const mine = $derived(folder?.mine === true);
	const smart = $derived(folder?.kind === 'smart');
	/** A reading list in its own order: numbered, with up and down buttons. */
	const listView = $derived(folder?.ordered === true && !smart && sort === '');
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
			const result = await listCollectionWorks(id, {
				limit: size,
				offset,
				sort: sort || undefined,
				includeHidden: showHidden
			});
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
	$effect(() => {
		const id = Number(page.params.id);
		if (!Number.isInteger(id) || id < 1) {
			notFound = true;
			loading = false;
			return;
		}
		if (id !== lastId) {
			lastId = id;
			sort = '';
			showHidden = false;
			void open(id);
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
			note = `“${work.title}” is no longer in this folder.`;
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
	<title>{folder ? `${folder.name} · moreader` : 'Folder · moreader'}</title>
</svelte:head>

{#if loading && !folder}
	<p class="muted" role="status">Loading…</p>
{:else if notFound}
	<div class="card">
		<h1>Folder not found</h1>
		<p class="muted">It may have been deleted, or it is no longer shared with you.</p>
		<a class="btn secondary" href={resolve('/folders')}>Back to folders</a>
	</div>
{:else if error && !folder}
	<p class="alert" role="alert">{error}</p>
{:else if folder}
	<header class="head">
		<div class="title">
			<h1>{folder.name}</h1>
			<p class="badges">
				{#if smart}<span class="badge">smart folder</span>{/if}
				{#if folder.ordered}<span class="badge">reading list</span>{/if}
				{#if folder.visibility === 'shared'}<span class="badge">shared</span>{/if}
				{#if !mine}<span class="muted">by {folder.owner ?? 'someone'} · read-only</span>{/if}
			</p>
			{#if folder.description}<p class="description">{folder.description}</p>{/if}
		</div>
		{#if mine}
			<div class="row actions">
				<button class="btn secondary small" type="button" onclick={() => (editing = true)}>
					Edit
				</button>
				<button class="btn secondary small" type="button" onclick={() => (moving = true)}>
					Move to…
				</button>
				{#if confirmingDelete}
					<div class="row" role="group" aria-label="Confirm deleting {folder.name}">
						<span>Delete “{folder.name}”? Its books stay in the library.</span>
						<button class="btn danger small" type="button" disabled={busy} onclick={destroy}>
							Delete
						</button>
						<button
							class="btn secondary small"
							type="button"
							onclick={() => (confirmingDelete = false)}
						>
							Cancel
						</button>
					</div>
				{:else}
					<button
						class="btn secondary small"
						type="button"
						onclick={() => (confirmingDelete = true)}
					>
						Delete
					</button>
				{/if}
			</div>
		{/if}
	</header>

	{#if smart && filterText.length > 0}
		<p class="muted filter-line" data-testid="smart-filter">
			Shows books matching {filterMatch === 'any' ? 'any' : 'all'} of:
			{#each filterText as text, i (i)}
				<span class="chip">{text}</span>
			{/each}
		</p>
	{/if}

	<div class="toolbar">
		<label class="visually-hidden" for="folder-sort">Sort</label>
		<select id="folder-sort" bind:value={sort} onchange={() => void reloadWorks()}>
			{#each SORTS as s (s.value)}
				<option value={s.value}>
					{s.value === '' ? (folder.ordered ? 'My order' : 'Default order') : s.label}
				</option>
			{/each}
		</select>
		{#if smart}
			<label class="check">
				<input type="checkbox" bind:checked={showHidden} onchange={() => void reloadWorks()} />
				Show hidden
			</label>
		{/if}
		{#if !loading}
			<span class="muted count" role="status">{total} {total === 1 ? 'book' : 'books'}</span>
		{/if}
	</div>

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}

	{#if loading}
		<p class="muted" role="status">Loading…</p>
	{:else if works.length === 0}
		<div class="card empty">
			<h2>Nothing here yet</h2>
			{#if smart}
				<p class="muted">No book matches this filter right now.</p>
			{:else}
				<p class="muted">
					Add books from the library: use “Select” there, or the “…” menu on a book.
				</p>
				<a class="btn secondary" href={resolve('/')}>Open the library</a>
			{/if}
		</div>
	{:else if listView}
		<ol class="reading-list" aria-label="{folder.name}, in reading order">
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
						{#if work.hidden}<span class="badge">hidden</span>{/if}
					</span>
					{#if mine}
						<span class="row buttons">
							<button
								class="btn secondary small"
								type="button"
								disabled={busy || !canMoveBy(works.length, i, -1)}
								aria-label="Move {work.title} up"
								onclick={() => reorder(i, i - 1)}
							>
								↑
							</button>
							<button
								class="btn secondary small"
								type="button"
								disabled={busy || !canMoveBy(works.length, i, 1)}
								aria-label="Move {work.title} down"
								onclick={() => reorder(i, i + 1)}
							>
								↓
							</button>
							<button class="btn secondary small" type="button" onclick={() => removeWork(work)}>
								Remove<span class="visually-hidden"> {work.title}</span>
							</button>
						</span>
					{/if}
				</li>
			{/each}
		</ol>
		<span class="visually-hidden" role="status" aria-live="polite">{announce}</span>
		{#if hasMore}
			<p class="muted">Showing the first {works.length} of {total}.</p>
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
					<p class="muted" role="status">Loading more…</p>
				{:else}
					<button class="btn secondary" type="button" onclick={more}>Load more</button>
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
