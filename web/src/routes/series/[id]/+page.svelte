<script lang="ts">
	import { untrack } from 'svelte';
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
	import AppliedChips from '../../../lib/components/library/AppliedChips.svelte';
	import Cover from '../../../lib/components/Cover.svelte';
	import SeriesWorkRow from '../../../lib/components/SeriesWorkRow.svelte';
	import { errorMessage } from '../../../lib/format';
	import { t } from '../../../lib/i18n/index.svelte';
	import { genreName } from '../../../lib/library/genres';
	import { matchingWorks } from '../../../lib/library/counts';
	import { applied, currentFilters } from '../../../lib/library/applied.svelte';
	import { emptyFilters, filtersJson, filtersText, isEmpty } from '../../../lib/library/filters';
	import { viewMemory } from '../../../lib/library/view';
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

	// The Library's filters carry over: only the matching volumes are listed (ADR 0023).
	const filters = $derived(currentFilters(page.url.searchParams));
	const narrowedKey = $derived(filtersText(filters) ?? '');
	let matching = $state<Set<number> | null>(null);
	$effect(() => {
		const id = Number(page.params.id);
		const key = narrowedKey;
		const includeHidden = filters.showHidden;
		let current = true;
		matching = null;
		if (key === '' || !Number.isInteger(id) || id < 1) return;
		const inside = untrack(() => filtersJson(filters, [{ series: id }]));
		matchingWorks({ filter: inside, includeHidden }).then(
			(works) => {
				if (current) matching = new Set(works.map((w) => w.id));
			},
			(e) => {
				if (current) note = errorMessage(e);
			}
		);
		return () => {
			current = false;
		};
	});
	const listed = $derived(
		series ? series.works.filter((w) => matching === null || matching.has(w.id)) : []
	);

	const groups = $derived(series ? groupSeriesWorks(listed) : []);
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
	<title>{t('web.pageTitle.suffix', { page: series ? series.name : t('common.series') })}</title>
</svelte:head>

<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
<p><a href={viewMemory.href('series', applied.filters)}>{t('web.series.back')}</a></p>

{#if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if notFound}
	<div class="card">
		<h1>{t('web.series.notFound')}</h1>
		<p class="muted">{t('web.series.removed')}</p>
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
				{t('common.books', { count: series.works.length })}{#if done > 0}
					· {t('web.series.readCount', { count: done })}{/if}
				{#if byline}· {byline}{/if}
			</p>
			<Chips
				items={series.age_rating ? [series.age_rating] : []}
				label={t('web.series.ageRating')}
				tone="accent"
			/>
			<Chips
				items={series.genres ?? []}
				label={t('web.series.genres')}
				text={genreName}
				href={(g) => `/?genre=${encodeURIComponent(g)}`}
			/>
			<Chips
				items={series.tags ?? []}
				label={t('web.series.tags')}
				href={(tag) => `/?tag=${encodeURIComponent(tag)}`}
			/>
			{#if goHref}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
				<a class="btn" href={goHref} data-testid="series-continue">
					{continueLabel(series.works)}
				</a>
			{/if}
		</div>
	</article>

	{#if note}<p class="alert" role="alert">{note}</p>{/if}

	<AppliedChips
		filters={isEmpty(filters) ? emptyFilters() : filters}
		clearHref="{resolve('/series/[id]', { id: String(series.id) })}?filters=none"
		onclear={() => (applied.filters = emptyFilters())}
	/>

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
