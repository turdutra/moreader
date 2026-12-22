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
		listWorkClippings,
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

	/** The whole book is read, a few hundred at a time. */
	const PAGE_SIZE = 500;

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

	// The PDF documents and page pictures are only for this view.
	onDestroy(releasePdfPages);

	/** What the server filters and orders by: another value means another list. */
	const listKey = $derived(JSON.stringify([workId, params.kind, params.order]));

	/** Cards stay mounted while the list is read again: an open note editor keeps its text. */
	async function load(id: number) {
		const mine = ++generation;
		loading = true;
		error = null;
		try {
			const found: ClippingEntry[] = [];
			for (;;) {
				const result = await listWorkClippings(id, {
					kind: params.kind ?? undefined,
					sort: params.order,
					limit: PAGE_SIZE,
					offset: found.length
				});
				if (mine !== generation) return;
				found.push(...result.items);
				if (result.items.length === 0 || found.length >= result.total) break;
			}
			all = found;
			work = found[0]?.work ?? work;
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
	<title>{t('web.pageTitle.suffix', { page: work?.title ?? t('web.clippings.title') })}</title>
</svelte:head>

<p><a href={resolve('/journal')}>{t('web.clippings.backJournal')}</a></p>

<h1>{work?.title ?? t('web.clippings.title')}</h1>
{#if work?.gone}<p class="muted">{t('web.journal.gone')}</p>{/if}

<div class="toolbar">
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
		{#if params.kind !== null}
			<h2>{t('web.clippings.noMatches')}</h2>
			<button class="btn secondary" type="button" onclick={() => address({ kind: null })}>
				{t('common.clearFilter')}
			</button>
		{:else}
			<h2>{t('web.clippings.emptyTitle')}</h2>
			<p class="muted">{t('web.clippings.emptyBody')}</p>
		{/if}
	</div>
{:else}
	<div class="wall" aria-busy={loading}>
		{#each all as entry (entry.id)}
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

	.wall {
		columns: 18rem;
		column-gap: 1rem;
	}

	.empty {
		text-align: center;
		padding: 2.5rem 1rem;
	}
</style>
