<script lang="ts">
	import { bands, labelEvery, maxTotal, niceTicks, stack, type ChartSeries } from '../charts';
	import { t } from '../i18n/index.svelte';

	interface Props {
		/** One label per column, shown on the x axis (`Jan`) and in the tooltip and table. */
		labels: string[];
		/** A longer name for each column for the tooltip and the table (defaults to `labels`). */
		fullLabels?: string[];
		series: ChartSeries[];
		/** What the chart shows; it is the accessible name. */
		title: string;
		/** What one unit is, for the text alternatives. */
		unit?: 'book' | 'rating';
		height?: number;
	}

	let { labels, fullLabels, series, title, unit = 'book', height = 220 }: Props = $props();

	const margin = { top: 8, right: 8, bottom: 26, left: 30 };
	const GAP = 2; // space between stacked segments, in pixels

	let width = $state(600);
	let active = $state<number | null>(null);

	const plotW = $derived(Math.max(40, width - margin.left - margin.right));
	const plotH = $derived(height - margin.top - margin.bottom);
	const columns = $derived(labels.map((_, i) => series.map((s) => s.values[i] ?? 0)));
	const ticks = $derived(niceTicks(maxTotal(columns)));
	const top = $derived(ticks.at(-1) ?? 1);
	const slots = $derived(bands(labels.length, plotW));
	const every = $derived(labelEvery(plotW / Math.max(1, labels.length), 34));
	const names = $derived(fullLabels ?? labels);
	const total = $derived(columns.reduce((sum, col) => sum + col.reduce((a, b) => a + b, 0), 0));

	function tickY(tick: number): number {
		return plotH - (tick / top) * plotH;
	}

	const counted = (n: number): string =>
		unit === 'rating' ? t('web.chart.ratings', { count: n }) : t('common.books', { count: n });

	/** `Jan: 2 ebook, 1 audiobook` */
	function describe(i: number): string {
		const parts = series
			.map((s, k) => ({ s, n: columns[i]?.[k] ?? 0 }))
			.filter((p) => p.n > 0)
			.map((p) => (series.length > 1 ? `${p.n} ${p.s.label}` : counted(p.n)));
		return `${names[i]}: ${parts.length > 0 ? parts.join(', ') : t('web.chart.none')}`;
	}

	const summary = $derived(t('web.chart.summary', { title, total: counted(total) }));
	const tipLeft = $derived(
		active === null
			? 0
			: Math.min(width - 150, Math.max(0, margin.left + (slots[active]?.center ?? 0) - 70))
	);
</script>

<figure class="chart">
	{#if series.length > 1}
		<ul class="legend">
			{#each series as s (s.key)}
				<li><span class="swatch" style:background={s.color}></span>{s.label}</li>
			{/each}
		</ul>
	{/if}

	<div class="frame" bind:clientWidth={width}>
		<svg {width} {height} role="img" aria-label={summary}>
			<g transform="translate({margin.left} {margin.top})">
				{#each ticks as tick (tick)}
					<line class="grid" x1="0" x2={plotW} y1={tickY(tick)} y2={tickY(tick)} />
					<text class="axis" x="-6" y={tickY(tick)} dy="0.32em" text-anchor="end">{tick}</text>
				{/each}

				{#each slots as slot, i (i)}
					{#if columns[i]}
						{#each stack(columns[i], top, plotH) as seg (seg.series)}
							<rect
								x={slot.x}
								y={seg.y}
								width={slot.barWidth}
								height={seg.height}
								rx="2"
								fill={series[seg.series].color}
								stroke="var(--surface)"
								stroke-width={GAP / 2}
								opacity={active === null || active === i ? 1 : 0.55}
							/>
						{/each}
						{#if i % every === 0}
							<text class="axis" x={slot.center} y={plotH + 17} text-anchor="middle">
								{labels[i]}
							</text>
						{/if}
						<!-- A wider, invisible target per column for the hover tooltip. Keyboard and screen reader
					     users have the summary above and the table below instead. -->
						<rect
							class="hit"
							x={slot.start}
							y="0"
							width={plotW / labels.length}
							height={plotH}
							fill="transparent"
							onpointerenter={() => (active = i)}
							onpointerleave={() => (active = null)}
						/>
					{/if}
				{/each}
				<line class="base" x1="0" x2={plotW} y1={plotH} y2={plotH} />
			</g>
		</svg>
		{#if active !== null}
			<div class="tip" style:left="{tipLeft}px">{describe(active)}</div>
		{/if}
	</div>

	<details class="alt">
		<summary>{t('web.chart.asTable')}</summary>
		<div class="scroll">
			<table>
				<caption class="visually-hidden">{title}</caption>
				<thead>
					<tr>
						<th scope="col">&nbsp;</th>
						{#each series as s (s.key)}<th scope="col">{s.label}</th>{/each}
					</tr>
				</thead>
				<tbody>
					{#each names as name, i (i)}
						<tr>
							<th scope="row">{name}</th>
							{#each series as s, k (s.key)}<td>{columns[i]?.[k] ?? 0}</td>{/each}
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</details>
	<figcaption class="visually-hidden">{summary}</figcaption>
</figure>

<style>
	.chart {
		margin: 0;
	}

	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1rem;
		list-style: none;
		margin: 0 0 0.5rem;
		padding: 0;
		font-size: 0.875rem;
		color: var(--text);
	}

	.swatch {
		display: inline-block;
		width: 0.7rem;
		height: 0.7rem;
		border-radius: 2px;
		margin-right: 0.35rem;
		vertical-align: baseline;
	}

	.frame {
		position: relative;
		width: 100%;
	}

	svg {
		display: block;
		max-width: 100%;
	}

	.grid {
		stroke: var(--border);
		stroke-width: 1;
		opacity: 0.8;
	}

	.base {
		stroke: var(--muted);
		stroke-width: 1;
	}

	.axis {
		fill: var(--muted);
		font-size: 11px;
		font-variant-numeric: tabular-nums;
	}

	.tip {
		position: absolute;
		top: 0;
		width: max-content;
		max-width: 12rem;
		padding: 0.25rem 0.5rem;
		background: var(--surface);
		color: var(--text);
		border: 1px solid var(--border);
		border-radius: 6px;
		font-size: 0.8rem;
		box-shadow: var(--shadow-md);
		pointer-events: none;
	}

	.alt {
		margin-top: 0.5rem;
		font-size: 0.875rem;
	}

	.alt summary {
		cursor: pointer;
		color: var(--muted);
	}

	.scroll {
		overflow-x: auto;
	}

	table {
		border-collapse: collapse;
		margin-top: 0.5rem;
		font-variant-numeric: tabular-nums;
	}

	th,
	td {
		padding: 0.2rem 0.75rem;
		text-align: right;
		border-bottom: 1px solid var(--border);
	}

	th[scope='row'] {
		text-align: left;
		font-weight: 500;
	}
</style>
