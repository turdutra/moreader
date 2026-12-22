<script lang="ts">
	// The clippings of one book (ADR 0023, amendment): filtered by kind, newest first or in book
	// order. `?clipping=<id>` lands on one of them.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onDestroy, tick, untrack } from 'svelte';
	import {
		deleteClipping,
		getClipping,
		listSeriesClippings,
		listWorkClippings,
		updateClipping,
		type ClippingEntry,
		type JournalWork
	} from '../../api/journal';
	import { ApiError } from '../../api/client';
	import { getWork } from '../../api/works';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { openClipping } from '../../journal/open';
	import { releasePdfPages } from '../../journal/pdfPage';
	import { saved } from '../../journal/saved.svelte';
	import {
		CLIPPING_KINDS,
		clippingsHref,
		parseClippingUrl,
		type ClippingParams,
		type ClippingScope
	} from '../../journal/url';
	import ClippingCard from './ClippingCard.svelte';

	/** The whole book is read, a few hundred at a time. */
	const PAGE_SIZE = 500;
	const SEARCH_DELAY_MS = 300;
	const SCOPES = ['book', 'series'] as const;

	let { workId }: { workId: number } = $props();

	const params = $derived(parseClippingUrl(page.url.searchParams));
	/** The clipping the page was opened at; changing filters drops it from the address. */
	const focus = $derived(params.clipping);

	let all = $state<ClippingEntry[]>([]);
	let work = $state<JournalWork | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let generation = 0;
	let landed = false;
	/** The series, when another volume of it has clippings: only then there is the switch. */
	let series = $state.raw<{ id: number; name: string } | null>(null);
	let scope = $state<ClippingScope>('book');
	let searchText = $state(untrack(() => parseClippingUrl(page.url.searchParams).q));
	let searchInput: HTMLInputElement | undefined = $state();
	let debounce: ReturnType<typeof setTimeout> | undefined;

	/** The list by volume (one group, without a heading, for this book alone). */
	const groups = $derived.by(() => {
		const found: { work: JournalWork; entries: ClippingEntry[] }[] = [];
		for (const entry of all) {
			const last = found.at(-1);
			if (last?.work.id === entry.work.id) last.entries.push(entry);
			else found.push({ work: entry.work, entries: [entry] });
		}
		return found;
	});

	// The PDF documents and page pictures are only for this view.
	onDestroy(() => {
		clearTimeout(debounce);
		releasePdfPages();
	});

	// Back and forward change the search box too.
	$effect(() => {
		const q = params.q;
		untrack(() => {
			if (searchInput !== document.activeElement && searchText.trim() !== q) searchText = q;
		});
	});

	function onSearch() {
		clearTimeout(debounce);
		debounce = setTimeout(() => address({ q: searchText, clipping: null }), SEARCH_DELAY_MS);
	}

	/** What was found out about the book, so that a search or a filter does not ask again. */
	let known: { key: string; value: Awaited<ReturnType<typeof readSeries>> } | null = null;
	/** The book's title, also when none of its clippings is listed. */
	let bookTitle = $state<string | null>(null);

	/**
	 * The book's series, if the switch applies: another volume has clippings. Comics and manga
	 * open on the whole series. A clipping of the book says which series it is in, also for a
	 * gone book; a book without one of its own is asked for.
	 */
	async function readSeries(id: number) {
		const one = { limit: 1 };
		const own = await listWorkClippings(id, one);
		let book = own.items[0]?.work;
		if (!book) {
			const found = await getWork(id);
			book = { ...found, kinds: found.items.map((i) => i.kind) };
		}
		bookTitle = book.title;
		if (!book.series) return null;
		const whole = await listSeriesClippings(book.series.id, one);
		if (whole.total <= own.total) return null;
		return {
			id: book.series.id,
			name: book.series.name,
			comics: book.kinds?.includes('comic') ?? false
		};
	}

	/**
	 * [`readSeries`], kept until a clipping is saved. When it fails (offline) this book alone, and
	 * it is asked again next time; a gone book (404) has no series here.
	 */
	async function seriesOf(id: number) {
		const key = `${id}:${saved.version}`;
		if (known?.key === key) return known.value;
		try {
			known = { key, value: await readSeries(id) };
			return known.value;
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) known = { key, value: null };
			return null;
		}
	}

	/** What the server filters and orders by: another value means another list. */
	const listKey = $derived(
		JSON.stringify([workId, params.kind, params.order, params.scope, params.q])
	);

	/** Cards stay mounted while the list is read again: an open note editor keeps its text. */
	async function load(id: number) {
		const mine = ++generation;
		loading = true;
		error = null;
		try {
			const whole = await seriesOf(id);
			if (mine !== generation) return;
			const shown: ClippingScope = whole
				? (params.scope ?? (whole.comics ? 'series' : 'book'))
				: 'book';
			const found: ClippingEntry[] = [];
			for (;;) {
				const query = {
					kind: params.kind ?? undefined,
					q: params.q || undefined,
					limit: PAGE_SIZE,
					offset: found.length
				};
				const result =
					whole && shown === 'series'
						? await listSeriesClippings(whole.id, query)
						: await listWorkClippings(id, { ...query, sort: params.order });
				if (mine !== generation) return;
				found.push(...result.items);
				if (result.items.length === 0 || found.length >= result.total) break;
			}
			all = found;
			series = whole;
			scope = shown;
			work = found.find((c) => c.work.id === id)?.work ?? work;
			loading = false;
			if (focus && !landed) {
				landed = true;
				await tick();
				document.getElementById(`clip-${focus}`)?.scrollIntoView({ block: 'center' });
			}
		} catch (e) {
			if (mine !== generation) return;
			error = errorMessage(e);
			loading = false;
		}
	}

	$effect(() => {
		void [listKey, saved.version];
		untrack(() => void load(workId));
	});

	function address(patch: Partial<ClippingParams>) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		return goto(clippingsHref(workId, { ...params, ...patch }), { replace: true, reset: false });
	}

	const title = $derived(
		(scope === 'series' ? series?.name : (work?.title ?? bookTitle)) ?? t('web.clippings.title')
	);

	async function open(entry: ClippingEntry) {
		// Back from the reader returns to this clipping.
		if (entry.kind !== 'moment' && focus !== entry.id) await address({ clipping: entry.id });
		openClipping(entry);
	}

	async function freshNote(entry: ClippingEntry): Promise<string> {
		return (await getClipping(entry.id)).note ?? '';
	}

	/** Null when stored, else why not (the card shows it and keeps the text). */
	async function note(entry: ClippingEntry, text: string): Promise<string | null> {
		try {
			const updated = await updateClipping(entry.id, { note: text.trim() || null });
			all = all.map((c) => (c.id === entry.id ? { ...c, ...updated } : c));
			return null;
		} catch (e) {
			return errorMessage(e);
		}
	}

	async function remove(entry: ClippingEntry) {
		try {
			await deleteClipping(entry.id);
			all = all.filter((c) => c.id !== entry.id);
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: title })}</title>
</svelte:head>

<p><a href={resolve('/journal')}>{t('web.clippings.backJournal')}</a></p>

<h1>{title}</h1>
{#if work?.gone && scope === 'book'}<p class="muted">{t('web.journal.gone')}</p>{/if}

{#if series}
	<div class="scope" role="group" aria-label={t('web.clippings.scope')}>
		{#each SCOPES as s (s)}
			<button
				type="button"
				class={['btn small', { secondary: scope !== s }]}
				aria-pressed={scope === s}
				onclick={() => address({ scope: s, clipping: null })}
			>
				{s === 'book' ? t('common.thisBook') : t('common.wholeSeries')}
			</button>
		{/each}
	</div>
{/if}

<div class="toolbar">
	<label class="visually-hidden" for="clip-search">{t('web.clippings.search')}</label>
	<input
		id="clip-search"
		type="search"
		autocomplete="off"
		placeholder={t('web.clippings.searchPlaceholder')}
		bind:this={searchInput}
		bind:value={searchText}
		oninput={onSearch}
	/>
	<label class="visually-hidden" for="clip-kind">{t('web.clippings.kindLabel')}</label>
	<select
		id="clip-kind"
		value={params.kind ?? ''}
		onchange={(e) =>
			address({
				kind: CLIPPING_KINDS.find((k) => k === e.currentTarget.value) ?? null,
				clipping: null
			})}
	>
		<option value="">{t('web.clippings.allKinds')}</option>
		{#each CLIPPING_KINDS as k (k)}
			<option value={k}>{t(`web.clippings.kind.${k}`)}</option>
		{/each}
	</select>
	{#if scope === 'book'}
		<label class="visually-hidden" for="clip-order">{t('common.sort')}</label>
		<select
			id="clip-order"
			value={params.order}
			onchange={(e) =>
				address({
					order: e.currentTarget.value === 'book' ? 'book' : 'newest',
					clipping: null
				})}
		>
			<option value="newest">{t('web.clippings.newest')}</option>
			<option value="book">{t('web.clippings.bookOrder')}</option>
		</select>
	{/if}
	{#if !loading && !error}
		<span class="count muted" role="status">
			{t('web.clippings.count', { count: all.length })}
		</span>
	{/if}
</div>

{#if error}<p class="alert" role="alert">{error}</p>{/if}

{#if loading && all.length === 0}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if all.length === 0 && !error}
	<div class="card empty">
		{#if params.kind !== null || params.q !== ''}
			<h2>{t('web.clippings.noMatches')}</h2>
			<button
				class="btn secondary"
				type="button"
				onclick={() => {
					searchText = '';
					void address({ kind: null, q: '' });
				}}
			>
				{t('common.clearFilter')}
			</button>
		{:else}
			<h2>{t('web.clippings.emptyTitle')}</h2>
			<p class="muted">{t('web.clippings.emptyBody')}</p>
		{/if}
	</div>
{:else}
	{#each groups as group (group.work.id)}
		{#if scope === 'series'}
			<h2 class="volume">
				{#if group.work.gone}
					{group.work.title} <span class="muted">{t('web.journal.gone')}</span>
				{:else}
					<a href={resolve('/works/[id]', { id: String(group.work.id) })}>{group.work.title}</a>
				{/if}
			</h2>
		{/if}
		<div class="wall" aria-busy={loading}>
			{#each group.entries as entry (entry.id)}
				<ClippingCard
					{entry}
					target={entry.id === focus}
					onopen={() => void open(entry)}
					onfresh={() => freshNote(entry)}
					onnote={(text) => note(entry, text)}
					ondelete={() => void remove(entry)}
				/>
			{/each}
		</div>
	{/each}
{/if}

<style>
	h1 {
		overflow-wrap: anywhere;
	}

	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
		margin-bottom: 1.25rem;
	}

	.count {
		margin-left: auto;
		font-size: 0.9rem;
	}

	.scope {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
		margin-bottom: 0.75rem;
	}

	.volume {
		font-size: var(--text-lg);
		overflow-wrap: anywhere;
	}

	.wall {
		columns: 18rem;
		column-gap: 1rem;
	}

	.empty {
		text-align: center;
		padding: 2.5rem 1rem;
	}
</style>
