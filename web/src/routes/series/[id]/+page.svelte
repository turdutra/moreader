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
	import BookRow from '../../../lib/components/BookRow.svelte';
	import AppliedChips from '../../../lib/components/library/AppliedChips.svelte';
	import Cover from '../../../lib/components/Cover.svelte';
	import GearIcon from '../../../lib/components/GearIcon.svelte';
	import Lazy from '../../../lib/components/Lazy.svelte';
	import Menu from '../../../lib/components/Menu.svelte';
	import SeriesAbout from '../../../lib/components/SeriesAbout.svelte';
	import SeriesWorkRow from '../../../lib/components/SeriesWorkRow.svelte';
	import { getWork, type WorkDetail } from '../../../lib/api/works';
	import { getSimilarToSeries, type SimilarBook } from '../../../lib/api/similar';
	import { loadBookRow } from '../../../lib/similar';
	import { errorMessage } from '../../../lib/format';
	import { session } from '../../../lib/session.svelte';
	import { t } from '../../../lib/i18n/index.svelte';
	import { genreName } from '../../../lib/library/genres';
	import { completenessLine } from '../../../lib/completeness';
	import { matchingWorks } from '../../../lib/library/counts';
	import { applied, currentFilters } from '../../../lib/library/applied.svelte';
	import { emptyFilters, filtersJson, filtersText, isEmpty } from '../../../lib/library/filters';
	import { viewMemory } from '../../../lib/library/view';
	import {
		continueLabel,
		finishedCount,
		firstUnfinished,
		groupSeriesWorks,
		identifyTarget,
		isReadable
	} from '../../../lib/series';

	let series = $state<SeriesDetail | null>(null);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let loading = $state(true);
	/** Works whose "Mark finished" is running. */
	let busy = $state<Record<number, true>>({});
	let note = $state<string | null>(null);
	/** What Identify did. */
	let identified = $state<string | null>(null);
	/** The volume being identified; the dialog is open while it is set. */
	let identifying = $state<WorkDetail | null>(null);

	$effect(() => {
		const id = Number(page.params.id);
		let current = true;
		series = null;
		error = null;
		notFound = false;
		loading = true;
		note = null;
		identified = null;
		identifying = null;
		repeated = false;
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

	// Asked for once the series is on screen, and again when it was identified as another.
	const shownId = $derived(series?.id ?? null);
	const shownSource = $derived(series?.source?.url ?? null);
	let similar = $state.raw<{ id: number; items: SimilarBook[] } | null>(null);
	$effect(() => {
		const id = shownId;
		void shownSource;
		similar = null;
		if (id === null) return;
		return loadBookRow(
			() => getSimilarToSeries(id),
			(found) => (similar = { id, items: found })
		);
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
	const completeness = $derived(completenessLine(series?.completeness));

	function readHref(work: SeriesWork): string | null {
		return typeof work.item_id === 'number'
			? resolve('/read/[itemId]', { itemId: String(work.item_id) })
			: null;
	}

	const identifyWork = $derived(
		series && session.user?.can_identify ? identifyTarget(series.works) : null
	);

	const mayHidePages = $derived(
		session.user?.can_identify === true &&
			(series?.works.some((w) => w.kinds.includes('comic')) ?? false)
	);
	let repeated = $state(false);
	const gearItems = $derived([
		...(identifyWork ? [{ id: 'identify', label: t('common.identify') }] : []),
		...(mayHidePages ? [{ id: 'repeated', label: t('common.repeatedPagesMenu') }] : [])
	]);

	async function identify() {
		const id = series?.id;
		if (!identifyWork) return;
		note = null;
		identified = null;
		try {
			const detail = await getWork(identifyWork.id);
			// Not if another series is on screen by now.
			if (series?.id === id && detail.can_identify) identifying = detail;
		} catch (e) {
			note = errorMessage(e);
		}
	}

	/** Identify changed the series: show it again, without the spinner. */
	async function changed(text: string) {
		identified = text;
		const id = series?.id;
		if (id === undefined) return;
		try {
			const detail = await getSeries(id);
			if (series?.id === id) series = detail;
		} catch (e) {
			note = errorMessage(e);
		}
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
<p><a href={viewMemory.href(applied.filters)}>{t('web.series.back')}</a></p>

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
		{#if gearItems.length > 0}
			<div class="corner" data-testid="series-gear">
				<Menu
					label={t('web.series.menu')}
					sections={[{ id: 'mine', items: gearItems }]}
					onselect={(id) => {
						if (id === 'repeated') repeated = true;
						else void identify();
					}}
					buttonClass="btn secondary gear"
					end
				>
					{#snippet icon()}<GearIcon />{/snippet}
				</Menu>
			</div>
		{/if}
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
			{#if completeness}<p class="muted" data-testid="series-completeness">{completeness}</p>{/if}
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
			{#key series.id}
				<SeriesAbout {series} />
			{/key}
			{#if goHref}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
				<a class="btn" href={goHref} data-testid="series-continue">
					{continueLabel(series.works)}
				</a>
			{/if}
		</div>
	</article>

	{#if note}<p class="alert" role="alert">{note}</p>{/if}
	{#if identified}<p class="alert ok" role="status">{identified}</p>{/if}

	{#if repeated}
		<Lazy
			load={() => import('../../../lib/components/RepeatedPagesDialog.svelte')}
			props={{ seriesId: series.id, onclose: () => (repeated = false) }}
		/>
	{/if}

	{#if identifying}
		<Lazy
			load={() => import('../../../lib/components/IdentifyDialog.svelte')}
			props={{
				work: identifying,
				admin: session.user?.role === 'admin',
				onchanged: changed,
				onclose: () => (identifying = null)
			}}
		/>
	{/if}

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

	{#if similar?.id === series.id}
		{#key series.id}
			<BookRow id="similar-books" heading={t('common.similarBooks')} items={similar.items} />
		{/key}
	{/if}
{/if}

<style>
	.series {
		/* The gear sits in its top right corner. */
		position: relative;
		display: grid;
		grid-template-columns: minmax(9rem, 14rem) 1fr;
		gap: 1.5rem 2rem;
		margin-bottom: 1.5rem;
		align-items: start;
	}

	@media (max-width: 36rem) {
		.series {
			grid-template-columns: 1fr;
			padding-top: 3rem;
		}

		.cover {
			max-width: 12rem;
		}
	}

	.corner {
		position: absolute;
		top: 0;
		right: 0;
	}

	.corner :global(.gear) {
		display: inline-flex;
		align-items: center;
		padding: 0.55rem 0.7rem;
	}

	@media (min-width: 36.01rem) {
		.info h1 {
			padding-right: 3.5rem;
		}
	}

	h1 {
		margin-bottom: 0.25rem;
		overflow-wrap: anywhere;
	}

	.info p {
		margin-top: 0;
	}

	.works {
		list-style: none;
		margin: 0 0 1.5rem;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}
</style>
