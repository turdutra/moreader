<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { ApiError } from '../../../lib/api/client';
	import {
		getSeries,
		markWorkFinished,
		seriesCoverWorkId,
		type SeriesDetail,
		type SeriesWork
	} from '../../../lib/api/comics';
	import Chips from '../../../lib/components/Chips.svelte';
	import Cover from '../../../lib/components/Cover.svelte';
	import SeriesWorkRow from '../../../lib/components/SeriesWorkRow.svelte';
	import { errorMessage } from '../../../lib/format';
	import {
		continueLabel,
		finishedCount,
		firstUnfinished,
		groupSeriesWorks,
		isReadable
	} from '../../../lib/series';

	let series = $state<SeriesDetail | null>(null);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let loading = $state(true);
	/** Works whose "Mark finished" is running. */
	let busy = $state<Record<number, true>>({});
	let note = $state<string | null>(null);

	$effect(() => {
		const id = Number(page.params.id);
		let current = true;
		series = null;
		error = null;
		notFound = false;
		loading = true;
		note = null;
		if (!Number.isInteger(id) || id < 1) {
			notFound = true;
			loading = false;
			return;
		}
		getSeries(id)
			.then((detail) => {
				if (current) series = detail;
			})
			.catch((e) => {
				if (!current) return;
				if (e instanceof ApiError && e.status === 404) notFound = true;
				else error = errorMessage(e);
			})
			.finally(() => {
				if (current) loading = false;
			});
		return () => {
			current = false;
		};
	});

	const groups = $derived(series ? groupSeriesWorks(series.works) : []);
	const target = $derived(series ? firstUnfinished(series.works) : null);
	const firstReadable = $derived(series?.works.find(isReadable) ?? null);
	const go = $derived(target ?? firstReadable);
	const goHref = $derived(go ? readHref(go) : null);
	const done = $derived(series ? finishedCount(series.works) : 0);
	const coverWorkId = $derived(
		series ? (seriesCoverWorkId(series) ?? series.works[0]?.id ?? null) : null
	);
	const byline = $derived((series?.authors ?? []).map((a) => a.name).join(', '));

	function readHref(work: SeriesWork): string | null {
		return typeof work.item_id === 'number'
			? resolve('/read/[itemId]', { itemId: String(work.item_id) })
			: null;
	}

	async function finish(work: SeriesWork) {
		busy[work.id] = true;
		note = null;
		try {
			await markWorkFinished(work.id);
			if (series) {
				series = {
					...series,
					works: series.works.map((w) =>
						w.id === work.id ? { ...w, my_read_status: 'finished', progress_percent: 100 } : w
					)
				};
			}
		} catch (e) {
			note = errorMessage(e);
		} finally {
			delete busy[work.id];
		}
	}
</script>

<svelte:head>
	<title>{series ? `${series.name} · moreader` : 'Series · moreader'}</title>
</svelte:head>

<p><a href={resolve('/series')}>← Series</a></p>

{#if loading}
	<p class="muted" role="status">Loading…</p>
{:else if notFound}
	<div class="card">
		<h1>Series not found</h1>
		<p class="muted">It may have been removed from the library.</p>
	</div>
{:else if error}
	<p class="alert" role="alert">{error}</p>
{:else if series}
	<article class="series">
		<div class="cover">
			<Cover
				workId={coverWorkId ?? 0}
				title={series.name}
				by={byline}
				hasCover={coverWorkId !== null}
				size="full"
				eager
			/>
		</div>
		<div class="info">
			<h1>{series.name}</h1>
			<p class="muted">
				{series.works.length}
				{series.works.length === 1 ? 'book' : 'books'}{#if done > 0}
					· {done} read{/if}
				{#if byline}· {byline}{/if}
			</p>
			<Chips
				items={series.age_rating ? [series.age_rating] : []}
				label="Age rating"
				tone="accent"
			/>
			<Chips items={series.genres ?? []} label="Genres" />
			<Chips items={series.tags ?? []} label="Tags" />
			{#if series.description}
				<!-- Plain text only: never {@html}. -->
				<p class="description">{series.description}</p>
			{/if}
			{#if goHref}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
				<a class="btn" href={goHref} data-testid="series-continue">
					{continueLabel(series.works)}
				</a>
			{/if}
		</div>
	</article>

	{#if note}<p class="alert" role="alert">{note}</p>{/if}

	{#each groups as group (group.key)}
		<section aria-labelledby="g-{group.key}">
			{#if groups.length > 1 || group.key !== 'volumes'}
				<h2 id="g-{group.key}">{group.title}</h2>
			{:else}
				<h2 id="g-{group.key}" class="visually-hidden">{group.title}</h2>
			{/if}
			<ul class="works">
				{#each group.works as work (work.id)}
					<SeriesWorkRow {work} busy={busy[work.id] === true} onfinish={finish} />
				{/each}
			</ul>
		</section>
	{/each}
{/if}

<style>
	.series {
		display: grid;
		grid-template-columns: minmax(9rem, 14rem) 1fr;
		gap: 1.5rem 2rem;
		margin-bottom: 1.5rem;
		align-items: start;
	}

	@media (max-width: 36rem) {
		.series {
			grid-template-columns: 1fr;
		}

		.cover {
			max-width: 12rem;
		}
	}

	h1 {
		margin-bottom: 0.25rem;
		overflow-wrap: anywhere;
	}

	.info p {
		margin-top: 0;
	}

	.description {
		white-space: pre-line;
		max-width: 65ch;
		overflow-wrap: anywhere;
	}

	.works {
		list-style: none;
		margin: 0 0 1.5rem;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}
</style>
