<script lang="ts">
	// The full charts behind the Journal's stats strip: the year chosen there, or all time.
	import { getStats, type ScopeInfo, type StatsInfo } from '../../api/reviews';
	import BarChart from '../BarChart.svelte';
	import YearActivity from './YearActivity.svelte';
	import type { ChartSeries } from '../../charts';
	import { monthName, monthShort } from '../../dates';
	import { errorMessage } from '../../format';
	import { intlLocale, t } from '../../i18n/index.svelte';
	import { genreName } from '../../library/genres';

	interface Props {
		/** The year of the strip (the server's current one when left out). */
		year?: number;
	}

	let { year: requestedYear }: Props = $props();

	let stats = $state<StatsInfo | null>(null);
	let error = $state<string | null>(null);
	let loading = $state(true);
	let scope = $state<'year' | 'all'>('year');

	$effect(() => {
		const wanted = requestedYear;
		let current = true;
		loading = true;
		getStats(wanted)
			.then((s) => {
				if (!current) return;
				stats = s;
				error = null;
			})
			.catch((e) => {
				if (current) error = errorMessage(e);
			})
			.finally(() => {
				if (current) loading = false;
			});
		return () => {
			current = false;
		};
	});

	const shown = $derived<ScopeInfo | null>(
		stats ? (scope === 'year' ? stats.selected : stats.all_time) : null
	);
	const scopeName = $derived(
		scope === 'year' && stats ? String(stats.year) : t('web.stats.allTimeScope')
	);

	function formatSeries(rows: { ebook: number; audiobook: number; unknown: number }[]) {
		const series: ChartSeries[] = [
			{
				key: 'ebook',
				label: t('common.ebook'),
				color: 'var(--chart-ebook)',
				values: rows.map((r) => r.ebook)
			},
			{
				key: 'audiobook',
				label: t('common.audiobook'),
				color: 'var(--chart-audiobook)',
				values: rows.map((r) => r.audiobook)
			}
		];
		// "Unknown" only gets a bar and a legend entry when something has no format.
		if (rows.some((r) => r.unknown > 0)) {
			series.push({
				key: 'unknown',
				label: t('web.stats.formatUnknown'),
				color: 'var(--chart-other)',
				values: rows.map((r) => r.unknown)
			});
		}
		return series;
	}

	const monthSeries = $derived(stats ? formatSeries(stats.months) : []);
	const yearSeries = $derived(stats ? formatSeries(stats.years) : []);
	const ratingSeries = $derived<ChartSeries[]>(
		shown
			? [
					{
						key: 'ratings',
						label: t('web.stats.ratingsSeries'),
						color: 'var(--star)',
						values: shown.rating_distribution
					}
				]
			: []
	);
	const ratingLabels = Array.from({ length: 10 }, (_, i) => String((i + 1) / 2));
	const ratingFullLabels = $derived(
		Array.from({ length: 10 }, (_, i) => {
			const n = (i + 1) / 2;
			return Number.isInteger(n)
				? t('common.stars', { count: n })
				: t('common.starsFraction', { value: n.toLocaleString(intlLocale()) });
		})
	);

	function number(n: number): string {
		return n.toLocaleString(intlLocale());
	}

	function hours(h: number): string {
		return h >= 10
			? String(Math.round(h))
			: h.toLocaleString(intlLocale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 });
	}
</script>

<div class="charts" data-testid="stats-charts">
	{#if error}
		<p class="alert" role="alert">{error}</p>
	{:else if loading && !stats}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if stats && shown}
		<div class="toolbar">
			<div class="row" role="group" aria-label={t('web.stats.totalsFor')}>
				<button
					class={['btn small', scope !== 'year' && 'secondary']}
					type="button"
					aria-pressed={scope === 'year'}
					onclick={() => (scope = 'year')}
				>
					{stats.year}
				</button>
				<button
					class={['btn small', scope !== 'all' && 'secondary']}
					type="button"
					aria-pressed={scope === 'all'}
					onclick={() => (scope = 'all')}
				>
					{t('web.stats.allTime')}
				</button>
			</div>
		</div>

		{#if stats.all_time.books_finished === 0 && stats.all_time.rating_count === 0}
			<div class="card">
				<h3>{t('web.stats.nothingTitle')}</h3>
				<p class="muted">{t('web.stats.nothingBody')}</p>
			</div>
		{/if}

		<h3 class="visually-hidden">{t('web.stats.totalsForScope', { scope: scopeName })}</h3>
		<dl class="totals">
			<div class="card">
				<dt>{t('web.stats.booksFinished')}</dt>
				<dd>{number(shown.books_finished)}</dd>
				{#if shown.distinct_works !== shown.books_finished}
					<dd class="sub muted">
						{t('web.stats.different', { count: number(shown.distinct_works) })}
					</dd>
				{/if}
			</div>
			<div class="card">
				<dt>{t('common.pagesRead')}</dt>
				<dd>{number(shown.pages_read)}</dd>
				<dd class="sub muted">{t('web.stats.inEbooks')}</dd>
			</div>
			<div class="card">
				<dt>{t('common.hoursRead')}</dt>
				<dd>{shown.hours_read > 0 ? hours(shown.hours_read) : '—'}</dd>
			</div>
			<div class="card">
				<dt>{t('web.stats.hours')}</dt>
				<dd>{shown.hours_listened > 0 ? hours(shown.hours_listened) : '—'}</dd>
				{#if shown.hours_listened <= 0}<dd class="sub muted">{t('web.stats.noListening')}</dd>{/if}
			</div>
			<div class="card">
				<dt>{t('web.stats.average')}</dt>
				<dd>
					{shown.average_rating === null
						? '—'
						: `${shown.average_rating.toLocaleString(intlLocale())} ★`}
				</dd>
				<dd class="sub muted">{t('web.stats.ratingCount', { count: shown.rating_count })}</dd>
			</div>
		</dl>

		<YearActivity {stats} />

		<section class="card" aria-labelledby="months-h">
			<h3 id="months-h">{t('web.stats.perMonth', { year: stats.year })}</h3>
			<BarChart
				title={t('web.stats.perMonthChart', { year: stats.year })}
				labels={stats.months.map((m) => monthShort(m.month))}
				fullLabels={stats.months.map((m) => monthName(m.month))}
				series={monthSeries}
			/>
		</section>

		<section class="card" aria-labelledby="years-h">
			<h3 id="years-h">{t('web.stats.perYear')}</h3>
			{#if stats.years.length === 0}
				<p class="muted">{t('web.stats.noFinished')}</p>
			{:else}
				<BarChart
					title={t('web.stats.perYear')}
					labels={stats.years.map((y) => String(y.year))}
					series={yearSeries}
				/>
			{/if}
		</section>

		<section class="card" aria-labelledby="ratings-h">
			<h3 id="ratings-h">{t('web.stats.ratingsScope', { scope: scopeName })}</h3>
			{#if shown.rating_count === 0}
				<p class="muted">{t('web.stats.noRatings')}</p>
			{:else}
				<BarChart
					title={t('web.stats.ratingsChart', { scope: scopeName })}
					labels={ratingLabels}
					fullLabels={ratingFullLabels}
					series={ratingSeries}
					unit="rating"
					height={180}
				/>
			{/if}
		</section>

		<section class="card" aria-labelledby="authors-h">
			<h3 id="authors-h">{t('web.stats.topAuthors', { scope: scopeName })}</h3>
			{#if shown.top_authors.length === 0}
				<p class="muted">{t('web.stats.noFinished')}</p>
			{:else}
				<ol class="authors">
					{#each shown.top_authors as author (author.id)}
						<li>
							<span class="name">{author.name}</span>
							<span class="bar" aria-hidden="true">
								<span
									class="fill"
									style:width="{(author.books / shown.top_authors[0].books) * 100}%"
								></span>
							</span>
							<span class="n">{author.books}</span>
						</li>
					{/each}
				</ol>
			{/if}
		</section>

		<section class="card" aria-labelledby="genres-h">
			<h3 id="genres-h">{t('web.stats.topGenres', { scope: scopeName })}</h3>
			{#if shown.genres.length === 0}
				<p class="muted">{t('web.stats.noFinished')}</p>
			{:else}
				<ol class="authors">
					{#each shown.genres as genre (genre.slug)}
						<li>
							<span class="name">{genreName(genre.slug)}</span>
							<span class="bar" aria-hidden="true">
								<span class="fill" style:width="{(genre.books / shown.genres[0].books) * 100}%"
								></span>
							</span>
							<span class="n">{genre.books}</span>
						</li>
					{/each}
				</ol>
			{/if}
		</section>
	{/if}
</div>

<style>
	h3 {
		font-family: var(--font-heading);
		font-weight: var(--weight-regular);
	}

	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem 1.5rem;
		align-items: end;
		margin-bottom: 1.25rem;
	}

	.totals {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(9.5rem, 1fr));
		gap: 0.75rem;
		margin: 0 0 1.25rem;
	}

	.totals .card {
		margin: 0;
		padding: 0.8rem 1rem;
	}

	dt {
		color: var(--muted);
		font-size: 0.85rem;
	}

	dd {
		margin: 0;
		font-size: 1.7rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		line-height: 1.2;
	}

	dd.sub {
		font-size: 0.8rem;
		font-weight: 400;
	}

	.authors {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}

	.authors li {
		display: grid;
		grid-template-columns: minmax(6rem, 14rem) 1fr 2.5rem;
		gap: 0.75rem;
		align-items: center;
	}

	.name {
		overflow-wrap: anywhere;
	}

	.bar {
		height: 0.6rem;
		background: var(--border);
		border-radius: 4px;
		overflow: hidden;
	}

	.fill {
		display: block;
		height: 100%;
		background: var(--chart-ebook);
		border-radius: 4px;
	}

	.n {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}

	@media (max-width: 30rem) {
		.authors li {
			grid-template-columns: 1fr 2.5rem;
		}

		.bar {
			display: none;
		}
	}
</style>
