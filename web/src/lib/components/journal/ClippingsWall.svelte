<script lang="ts">
	// The Clippings view of the Journal: every quote, region, page and moment, filtered by kind,
	// book and words. `focus` is the clipping of `/journal/clippings/<id>`.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onDestroy, tick, untrack } from 'svelte';
	import { SvelteMap } from 'svelte/reactivity';
	import {
		deleteClipping,
		getClipping,
		journalExportUrl,
		listClippings,
		updateClipping,
		type ClippingEntry,
		type JournalWork
	} from '../../api/journal';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { openClipping } from '../../journal/open';
	import { releasePdfPages } from '../../journal/pdfPage';
	import { saved } from '../../journal/saved.svelte';
	import {
		CLIPPING_KINDS,
		clippingsHref,
		parseClippingUrl,
		type ClippingParams
	} from '../../journal/url';
	import ClippingCard from './ClippingCard.svelte';
	import JournalTabs from './JournalTabs.svelte';

	const PAGE_SIZE = 60;
	const SEARCH_DELAY_MS = 300;

	let { focus = null }: { focus?: string | null } = $props();

	const params = $derived(parseClippingUrl(page.url.searchParams));
	const filtered = $derived(params.kind !== null || params.work !== null || params.q !== '');

	let items = $state<ClippingEntry[]>([]);
	/** The linked clipping when the list does not have it. */
	let extra = $state<ClippingEntry | null>(null);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let books = $state<JournalWork[]>([]);
	let generation = 0;

	let searchText = $state(untrack(() => params.q));
	let searchInput: HTMLInputElement | undefined = $state();
	let debounce: ReturnType<typeof setTimeout> | undefined;

	// The PDF documents and page pictures are only for this view.
	onDestroy(releasePdfPages);

	const shown = $derived(extra ? [extra, ...items] : items);
	const hasMore = $derived(items.length < total);

	function fetchPage(p: ClippingParams, offset: number) {
		return listClippings({
			kind: p.kind ?? undefined,
			workId: p.work ?? undefined,
			q: p.q,
			limit: PAGE_SIZE,
			offset
		});
	}

	/** The filter the cards on screen came from. */
	let loadedFor = '';

	/** Cards stay mounted while a list is read again: an open note editor keeps its text. */
	async function load(p: ClippingParams) {
		const mine = ++generation;
		const key = JSON.stringify(p);
		// The same filter again (something was saved): as many as are shown.
		const wanted = key === loadedFor ? Math.max(PAGE_SIZE, items.length) : PAGE_SIZE;
		loading = true;
		error = null;
		try {
			const found: ClippingEntry[] = [];
			let count: number;
			do {
				const result = await fetchPage(p, found.length);
				if (mine !== generation) return;
				found.push(...result.items);
				count = result.total;
				if (result.items.length === 0) break;
			} while (found.length < Math.min(wanted, count));
			const linked =
				focus && !found.some((c) => c.id === focus)
					? await getClipping(focus).catch(() => null)
					: null;
			if (mine !== generation) return;
			const first = loadedFor === '';
			items = found;
			total = count;
			extra = linked;
			loadedFor = key;
			loading = false;
			if (focus && first) {
				await tick();
				document.getElementById(`clip-${focus}`)?.scrollIntoView({ block: 'center' });
			}
		} catch (e) {
			if (mine !== generation) return;
			error = errorMessage(e);
			loading = false;
		}
	}

	async function more() {
		if (loadingMore || !hasMore) return;
		const mine = generation;
		loadingMore = true;
		try {
			const result = await fetchPage(params, items.length);
			if (mine === generation) {
				items = [...items, ...result.items.filter((c) => c.id !== extra?.id)];
				total = result.total;
			}
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loadingMore = false;
		}
	}

	$effect(() => {
		const { kind, work, q } = params;
		void saved.version;
		untrack(() => {
			if (searchInput !== document.activeElement && searchText.trim() !== q) searchText = q;
			void load({ kind, work, q });
		});
	});

	// The books to choose from: the ones that have clippings.
	$effect(() => {
		void saved.version;
		let current = true;
		(async () => {
			const found = new SvelteMap<number, JournalWork>();
			// Every clipping is read, so that no book is left out of the list.
			for (let offset = 0; current; offset += 500) {
				const result = await listClippings({ limit: 500, offset });
				for (const c of result.items) found.set(c.work.id, c.work);
				if (offset + result.items.length >= result.total || result.items.length === 0) break;
			}
			if (current) books = [...found.values()].sort((a, b) => a.title.localeCompare(b.title));
		})().catch(() => {});
		return () => {
			current = false;
		};
	});

	function filterBy(patch: Partial<ClippingParams>) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(clippingsHref({ ...params, ...patch }), { replace: true, reset: false });
	}

	function onSearch() {
		clearTimeout(debounce);
		debounce = setTimeout(() => filterBy({ q: searchText }), SEARCH_DELAY_MS);
	}

	async function open(entry: ClippingEntry) {
		// Back from the reader returns to this clipping.
		if (entry.kind !== 'moment' && focus !== entry.id) {
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
			await goto(clippingsHref(params, entry.id), { replace: true, reset: false });
		}
		openClipping(entry);
	}

	async function freshNote(entry: ClippingEntry): Promise<string> {
		return (await getClipping(entry.id)).note ?? '';
	}

	/** Null when stored, else why not (the card shows it and keeps the text). */
	async function note(entry: ClippingEntry, text: string): Promise<string | null> {
		try {
			const updated = await updateClipping(entry.id, { note: text.trim() || null });
			const patch = (c: ClippingEntry) => (c.id === entry.id ? { ...c, ...updated } : c);
			items = items.map(patch);
			extra = extra && patch(extra);
			return null;
		} catch (e) {
			return errorMessage(e);
		}
	}

	async function remove(entry: ClippingEntry) {
		try {
			await deleteClipping(entry.id);
			if (extra?.id === entry.id) extra = null;
			else {
				items = items.filter((c) => c.id !== entry.id);
				total = Math.max(0, total - 1);
			}
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('web.clippings.title') })}</title>
</svelte:head>

<h1>{t('web.nav.journal')}</h1>

<JournalTabs active="clippings" />

<form class="toolbar" role="search" onsubmit={(e) => e.preventDefault()}>
	<label class="visually-hidden" for="clip-search">{t('web.clippings.searchLabel')}</label>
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
			filterBy({ kind: CLIPPING_KINDS.find((k) => k === e.currentTarget.value) ?? null })}
	>
		<option value="">{t('web.clippings.allKinds')}</option>
		{#each CLIPPING_KINDS as k (k)}
			<option value={k}>{t(`web.clippings.kind.${k}`)}</option>
		{/each}
	</select>
	<label class="visually-hidden" for="clip-book">{t('web.clippings.bookLabel')}</label>
	<select
		id="clip-book"
		value={params.work ?? ''}
		onchange={(e) =>
			filterBy({ work: e.currentTarget.value === '' ? null : Number(e.currentTarget.value) })}
	>
		<option value="">{t('web.clippings.allBooks')}</option>
		{#each books as b (b.id)}
			<option value={b.id}>{b.title}</option>
		{/each}
	</select>
	{#if !loading && !error}
		<span class="count muted" role="status">{t('web.clippings.count', { count: total })}</span>
	{/if}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an API download -->
	<a class="export" href={journalExportUrl()} download>{t('common.export')}</a>
</form>

{#if error}<p class="alert" role="alert">{error}</p>{/if}

{#if loading && shown.length === 0}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if shown.length === 0}
	<div class="card empty">
		{#if filtered}
			<h2>{t('web.clippings.noMatches')}</h2>
			<button
				class="btn secondary"
				type="button"
				onclick={() => filterBy({ kind: null, work: null, q: '' })}
			>
				{t('common.clearFilter')}
			</button>
		{:else}
			<h2>{t('web.clippings.emptyTitle')}</h2>
			<p class="muted">{t('web.clippings.emptyBody')}</p>
		{/if}
	</div>
{:else}
	<div class="wall" aria-busy={loading}>
		{#each shown as entry (entry.id)}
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
	{#if hasMore}
		<p>
			<button class="btn secondary" type="button" disabled={loadingMore} onclick={more}>
				{loadingMore ? t('common.loading') : t('common.loadMore')}
			</button>
		</p>
	{/if}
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
		flex: 1 1 12rem;
	}

	.toolbar select {
		max-width: 100%;
	}

	.count {
		margin-left: auto;
		font-size: 0.9rem;
	}

	.export {
		font-size: var(--text-sm);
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
