<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { listHistory, getStats, type ReadEntry, type ReadStatus } from '../../lib/api/reviews';
	import Cover from '../../lib/components/Cover.svelte';
	import { describeDates } from '../../lib/dates';
	import { errorMessage, groupCredits, joinNames } from '../../lib/format';
	import { STATUS_LABELS, groupByYear, yearChoices } from '../../lib/history';
	import { t } from '../../lib/i18n/index.svelte';
	import { buildQuery } from '../../lib/url';

	const PAGE_SIZE = 100;
	const STATUSES = Object.keys(STATUS_LABELS) as ReadStatus[];

	// The filter lives in the URL (?year=&status=) like the library's.
	const year = $derived.by(() => {
		const n = Number(page.url.searchParams.get('year'));
		return Number.isInteger(n) && n >= 1000 && n <= 9999 ? n : null;
	});
	const status = $derived.by(() => {
		const s = page.url.searchParams.get('status');
		return STATUSES.find((x) => x === s) ?? null;
	});

	let entries = $state<ReadEntry[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let years = $state<number[]>([]);
	let generation = 0;

	const groups = $derived(groupByYear(entries));

	async function load(offset: number) {
		const mine = generation;
		try {
			const result = await listHistory({
				year: year ?? undefined,
				status: status ?? undefined,
				limit: PAGE_SIZE,
				offset
			});
			if (mine !== generation) return;
			entries = offset === 0 ? result.items : [...entries, ...result.items];
			total = result.total;
			error = null;
		} catch (e) {
			if (mine === generation) error = errorMessage(e);
		} finally {
			if (mine === generation) {
				loading = false;
				loadingMore = false;
			}
		}
	}

	$effect(() => {
		void year;
		void status;
		generation += 1;
		entries = [];
		loading = true;
		void load(0);
	});

	// The years to offer: the ones you finished something in, and this one.
	$effect(() => {
		getStats()
			.then((s) => (years = yearChoices(s.available_years, s.year)))
			.catch(() => (years = yearChoices([], new Date().getFullYear())));
	});

	function navigate(next: { year: number | null; status: ReadStatus | null }) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(`/history${buildQuery({ year: next.year, status: next.status })}`, {
			replace: true,
			reset: false
		});
	}

	function byline(entry: ReadEntry): string {
		const groups = groupCredits(entry.work.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : entry.work.authors);
	}

	function loadMore() {
		if (loading || loadingMore || entries.length >= total) return;
		loadingMore = true;
		void load(entries.length);
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('web.nav.history') })}</title>
</svelte:head>

<h1>{t('web.history.heading')}</h1>

<form class="toolbar" onsubmit={(e) => e.preventDefault()}>
	<label class="field">
		{t('web.stats.year')}
		<select
			value={year ?? ''}
			onchange={(e) => {
				const v = e.currentTarget.value;
				navigate({ year: v === '' ? null : Number(v), status });
			}}
		>
			<option value="">{t('web.history.allYears')}</option>
			{#each years as y (y)}<option value={y}>{y}</option>{/each}
		</select>
	</label>
	<label class="field">
		{t('common.status')}
		<select
			value={status ?? ''}
			onchange={(e) => {
				const v = e.currentTarget.value;
				navigate({ year, status: v === '' ? null : (v as ReadStatus) });
			}}
		>
			<option value="">{t('common.all')}</option>
			{#each STATUSES as s (s)}<option value={s}>{t(STATUS_LABELS[s])}</option>{/each}
		</select>
	</label>
	{#if !loading && !error}
		<span class="count muted" role="status">{t('common.reads', { count: total })}</span>
	{/if}
</form>

{#if error}
	<p class="alert" role="alert">{error}</p>
{:else if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if entries.length === 0}
	<div class="card empty">
		<h2>{t('web.history.nothing')}</h2>
		<p class="muted">{t('web.history.nothingBody')}</p>
		<a class="btn" href={resolve('/')}>{t('common.goToLibrary')}</a>
	</div>
{:else}
	{#each groups as group (group.year)}
		<section aria-labelledby="y{group.year}">
			<h2 id="y{group.year}">{group.year || t('web.history.undated')}</h2>
			<ul class="list">
				{#each group.entries as entry (entry.read.id)}
					<li>
						<a class="item" href={resolve('/works/[id]', { id: String(entry.work.id) })}>
							<span class="thumb">
								<Cover
									workId={entry.work.id}
									title={entry.work.title}
									hasCover={entry.work.cover_url !== null && entry.work.cover_url !== undefined}
								/>
							</span>
							<span class="text">
								<span class="title">{entry.work.title}</span>
								{#if byline(entry)}<span class="muted">{byline(entry)}</span>{/if}
								<span class="meta">
									<span class="status status-{entry.read.status}">
										{t(STATUS_LABELS[entry.read.status])}
									</span>
									<span class="dates">
										{describeDates(entry.read.started_on, entry.read.finished_on)}
									</span>
									{#if entry.read.format_hint}
										<span class="muted">
											{entry.read.format_hint === 'audiobook'
												? t('common.audiobook')
												: entry.read.format_hint === 'ebook'
													? t('common.ebook')
													: entry.read.format_hint}
										</span>
									{/if}
								</span>
							</span>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{/each}
	{#if entries.length < total}
		<p>
			<button class="btn secondary" type="button" disabled={loadingMore} onclick={loadMore}>
				{loadingMore ? t('common.loading') : t('common.loadMore')}
			</button>
		</p>
	{/if}
{/if}

<style>
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem 1rem;
		align-items: end;
		margin-bottom: 1.25rem;
	}

	.count {
		margin-left: auto;
	}

	.list {
		list-style: none;
		margin: 0 0 1.5rem;
		padding: 0;
		display: grid;
		gap: 0.75rem;
	}

	.item {
		display: flex;
		gap: 0.9rem;
		align-items: center;
		color: inherit;
		text-decoration: none;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		padding: 0.6rem 0.8rem;
	}

	.item:hover .title {
		color: var(--accent);
	}

	.thumb {
		flex: 0 0 3.2rem;
	}

	.text {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}

	.title {
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.75rem;
		align-items: center;
		font-size: 0.9rem;
	}

	.status {
		font-weight: 600;
		font-size: 0.75rem;
		padding: 0 0.5rem;
		border-radius: 999px;
		border: 1px solid var(--border);
	}

	.status-finished {
		color: var(--ok);
		border-color: var(--ok);
	}

	.status-reading {
		color: var(--accent);
		border-color: var(--accent);
	}

	.dates {
		font-variant-numeric: tabular-nums;
	}

	.empty {
		text-align: center;
		padding: 2.5rem 1rem;
	}

	.empty p {
		margin: 0 0 1rem;
	}
</style>
