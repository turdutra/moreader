<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { getStats, type ScopeInfo, type StatsInfo } from '../../lib/api/reviews';
	import BarChart from '../../lib/components/BarChart.svelte';
	import type { ChartSeries } from '../../lib/charts';
	import { monthName, monthShort } from '../../lib/dates';
	import { errorMessage } from '../../lib/format';
	import { yearChoices } from '../../lib/history';
	import { buildQuery } from '../../lib/url';

	const requestedYear = $derived.by(() => {
		const n = Number(page.url.searchParams.get('year'));
		return Number.isInteger(n) && n >= 1000 && n <= 9999 ? n : undefined;
	});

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
	const scopeName = $derived(scope === 'year' && stats ? String(stats.year) : 'all time');
	const choices = $derived(stats ? yearChoices(stats.available_years, stats.year) : []);

	function formatSeries(rows: { ebook: number; audiobook: number; unknown: number }[]) {
		const series: ChartSeries[] = [
			{
				key: 'ebook',
				label: 'Ebook',
				color: 'var(--chart-ebook)',
				values: rows.map((r) => r.ebook)
			},
			{
				key: 'audiobook',
				label: 'Audiobook',
				color: 'var(--chart-audiobook)',
				values: rows.map((r) => r.audiobook)
			}
		];
		// "Unknown" only gets a bar and a legend entry when something has no format.
		if (rows.some((r) => r.unknown > 0)) {
			series.push({
				key: 'unknown',
				label: 'Format not known',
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
						label: 'Ratings',
						color: 'var(--star)',
						values: shown.rating_distribution
					}
				]
			: []
	);
	const ratingLabels = Array.from({ length: 10 }, (_, i) => String((i + 1) / 2));
	const ratingFullLabels = Array.from({ length: 10 }, (_, i) => {
		const n = (i + 1) / 2;
		return `${n} ${n === 1 ? 'star' : 'stars'}`;
	});

	function select(year: number) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(`/stats${buildQuery({ year })}`, { replace: true, reset: false });
	}

	function number(n: number): string {
		return n.toLocaleString('en');
	}

	function hours(h: number): string {
		return h >= 10 ? String(Math.round(h)) : h.toFixed(1);
	}
</script>

<svelte:head>
	<title>Stats · moreader</title>
</svelte:head>

<h1>Reading stats</h1>

{#if error}
	<p class="alert" role="alert">{error}</p>
{:else if loading && !stats}
	<p class="muted" role="status">Loading…</p>
{:else if stats && shown}
	<div class="toolbar">
		<label class="field">
			Year
			<select value={stats.year} onchange={(e) => select(Number(e.currentTarget.value))}>
				{#each choices as y (y)}<option value={y}>{y}</option>{/each}
			</select>
		</label>
		<div class="row" role="group" aria-label="Totals for">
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
				All time
			</button>
		</div>
	</div>

	{#if stats.all_time.books_finished === 0 && stats.all_time.rating_count === 0}
		<div class="card">
			<h2>Nothing to count yet</h2>
			<p class="muted">
				Finish a book (mark it as finished on its page) and your numbers appear here.
			</p>
		</div>
	{/if}

	<h2 class="visually-hidden">Totals for {scopeName}</h2>
	<dl class="totals">
		<div class="card">
			<dt>Books finished</dt>
			<dd>{number(shown.books_finished)}</dd>
			{#if shown.distinct_works !== shown.books_finished}
				<dd class="sub muted">{number(shown.distinct_works)} different books</dd>
			{/if}
		</div>
		<div class="card">
			<dt>Pages read</dt>
			<dd>{number(shown.pages_read)}</dd>
			<dd class="sub muted">in finished ebooks</dd>
		</div>
		<div class="card">
			<dt>Hours listened</dt>
			<dd>{shown.hours_listened > 0 ? hours(shown.hours_listened) : '—'}</dd>
			{#if shown.hours_listened <= 0}<dd class="sub muted">not recorded yet</dd>{/if}
		</div>
		<div class="card">
			<dt>Average rating</dt>
			<dd>{shown.average_rating === null ? '—' : `${shown.average_rating} ★`}</dd>
			<dd class="sub muted">
				{shown.rating_count}
				{shown.rating_count === 1 ? 'rating' : 'ratings'}
			</dd>
		</div>
	</dl>

	<section class="card" aria-labelledby="months-h">
		<h2 id="months-h">Books finished per month, {stats.year}</h2>
		<BarChart
			title={`Books finished per month in ${stats.year}`}
			labels={stats.months.map((m) => monthShort(m.month))}
			fullLabels={stats.months.map((m) => monthName(m.month))}
			series={monthSeries}
		/>
	</section>

	<section class="card" aria-labelledby="years-h">
		<h2 id="years-h">Books finished per year</h2>
		{#if stats.years.length === 0}
			<p class="muted">No finished books yet.</p>
		{:else}
			<BarChart
				title="Books finished per year"
				labels={stats.years.map((y) => String(y.year))}
				series={yearSeries}
			/>
		{/if}
	</section>

	<section class="card" aria-labelledby="ratings-h">
		<h2 id="ratings-h">Ratings, {scopeName}</h2>
		{#if shown.rating_count === 0}
			<p class="muted">No ratings yet.</p>
		{:else}
			<BarChart
				title={`Ratings given, ${scopeName}, by number of stars`}
				labels={ratingLabels}
				fullLabels={ratingFullLabels}
				series={ratingSeries}
				unit="rating"
				height={180}
			/>
		{/if}
	</section>

	<section class="card" aria-labelledby="authors-h">
		<h2 id="authors-h">Most read authors, {scopeName}</h2>
		{#if shown.top_authors.length === 0}
			<p class="muted">No finished books yet.</p>
		{:else}
			<ol class="authors">
				{#each shown.top_authors as author (author.id)}
					<li>
						<span class="name">{author.name}</span>
						<span class="bar" aria-hidden="true">
							<span class="fill" style:width="{(author.books / shown.top_authors[0].books) * 100}%"
							></span>
						</span>
						<span class="n">{author.books}</span>
					</li>
				{/each}
			</ol>
		{/if}
	</section>
{/if}

<style>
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
