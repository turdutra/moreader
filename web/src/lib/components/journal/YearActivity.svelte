<script lang="ts">
	// The days of a year as a calendar, the streak, and "Your year" (ADR 0039, slice 3). Only
	// days with something in them can be chosen, so that a screen reader is not given 365 buttons.
	import { getActivity, type ActivityInfo, type StatsInfo } from '../../api/reviews';
	import { monthName } from '../../dates';
	import { errorMessage } from '../../format';
	import { intlLocale, t } from '../../i18n/index.svelte';
	import { busiestMonth, hasYearCard, level, months } from '../../journal/calendar';
	import { genreName } from '../../library/genres';
	import { duration } from '../../reading/pace';

	interface Props {
		stats: StatsInfo;
	}

	let { stats }: Props = $props();

	let activity = $state.raw<ActivityInfo | null>(null);
	let error = $state<string | null>(null);
	let chosen = $state<string | null>(null);

	$effect(() => {
		const year = stats.year;
		let current = true;
		chosen = null;
		getActivity(year).then(
			(a) => {
				if (!current) return;
				activity = a;
				error = null;
			},
			(e) => {
				if (current) error = errorMessage(e);
			}
		);
		return () => {
			current = false;
		};
	});

	const days = $derived(new Map(activity?.days.map((d) => [d.date, d])));
	const time = (seconds: number) =>
		seconds > 0 ? duration(seconds) : t('common.minutesShort', { minutes: 0 });
	const dateText = (date: string) =>
		new Date(`${date}T00:00:00Z`).toLocaleDateString(intlLocale(), {
			dateStyle: 'long',
			timeZone: 'UTC'
		});

	function levelOf(date: string) {
		const day = days.get(date);
		return level(day ? day.read_s + day.listened_s : 0);
	}

	function describe(date: string): string {
		const day = days.get(date);
		if (!day) return t('common.dayNothing', { date: dateText(date) });
		return t('common.daySummary', {
			date: dateText(date),
			read: time(day.read_s),
			listened: time(day.listened_s)
		});
	}

	const number = (n: number) => n.toLocaleString(intlLocale(), { maximumFractionDigits: 0 });
	const picked = $derived(stats.selected);
	const busiest = $derived(
		busiestMonth(stats.months.map((m) => m.ebook + m.audiobook + m.unknown))
	);
	const withCard = $derived(
		hasYearCard(stats.year, new Date()) &&
			(picked.books_finished > 0 || (activity?.days.length ?? 0) > 0)
	);
</script>

{#if error}
	<p class="alert" role="alert">{error}</p>
{:else if activity && activity.year === stats.year}
	<section class="card" aria-labelledby="days-h" data-testid="calendar">
		<h3 id="days-h">{t('common.calendarTitle', { year: activity.year })}</h3>
		<p class="muted small">{t('common.calendarHint')}</p>
		<p data-testid="streak">{t('common.currentStreak', { count: activity.current_streak })}</p>
		<div class="months">
			{#each months(activity.year) as m (m.month)}
				<div class="month" role="group" aria-label={monthName(m.month)}>
					<span class="name" aria-hidden="true">{monthName(m.month)}</span>
					<div class="grid">
						{#each { length: m.blank }, i (i)}<span></span>{/each}
						{#each m.days as date (date)}
							{#if days.has(date)}
								<button
									type="button"
									class="day l{levelOf(date)}"
									aria-label={describe(date)}
									aria-pressed={chosen === date}
									title={describe(date)}
									onclick={() => (chosen = date)}
								></button>
							{:else}
								<span class="day l0" aria-hidden="true"></span>
							{/if}
						{/each}
					</div>
				</div>
			{/each}
		</div>
		<p class="chosen" aria-live="polite">{chosen ? describe(chosen) : ''}</p>
	</section>

	{#if withCard}
		<section class="card" aria-labelledby="year-h" data-testid="your-year">
			<h3 id="year-h">{t('common.yourYear', { year: activity.year })}</h3>
			<dl>
				<div>
					<dt>{t('common.yearBooks')}</dt>
					<dd>{number(picked.books_finished)}</dd>
				</div>
				<div>
					<dt>{t('common.yearHours')}</dt>
					<dd>{number(picked.hours_read + picked.hours_listened)}</dd>
				</div>
				<div>
					<dt>{t('common.yearPages')}</dt>
					<dd>{number(picked.pages_read)}</dd>
				</div>
				<div>
					<dt>{t('common.longestStreak')}</dt>
					<dd>{t('common.days', { count: activity.longest_streak })}</dd>
				</div>
				{#if picked.best_rated.length > 0}
					<div>
						<dt>{t('common.yearBestRated')}</dt>
						<dd>{picked.best_rated[0].title} · {picked.best_rated[0].rating_half_stars / 2} ★</dd>
					</div>
				{/if}
				{#if picked.top_authors.length > 0}
					<div>
						<dt>{t('common.yearAuthor')}</dt>
						<dd>{picked.top_authors[0].name}</dd>
					</div>
				{/if}
				{#if picked.genres.length > 0}
					<div>
						<dt>{t('common.yearGenre')}</dt>
						<dd>{genreName(picked.genres[0].slug)}</dd>
					</div>
				{/if}
				{#if busiest !== null}
					<div>
						<dt>{t('common.yearMonth')}</dt>
						<dd>{monthName(busiest)}</dd>
					</div>
				{/if}
			</dl>
		</section>
	{/if}
{/if}

<style>
	h3 {
		font-family: var(--font-heading);
		font-weight: var(--weight-regular);
	}

	.small {
		font-size: var(--text-sm);
	}

	.months {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(8.5rem, 1fr));
		gap: 0.75rem 1rem;
	}

	.name {
		font-size: var(--text-xs);
		color: var(--muted);
		text-transform: capitalize;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(7, 1fr);
		gap: 2px;
	}

	.day {
		aspect-ratio: 1;
		padding: 0;
		border: 0;
		border-radius: 3px;
	}

	button.day {
		cursor: pointer;
	}

	button.day[aria-pressed='true'] {
		outline: 2px solid var(--text);
	}

	.l0 {
		background: color-mix(in srgb, var(--border) 60%, transparent);
	}

	.l1 {
		background: color-mix(in srgb, var(--accent) 30%, var(--surface));
	}

	.l2 {
		background: color-mix(in srgb, var(--accent) 50%, var(--surface));
	}

	.l3 {
		background: color-mix(in srgb, var(--accent) 75%, var(--surface));
	}

	.l4 {
		background: var(--accent);
	}

	.chosen {
		min-height: 1.5em;
		margin-bottom: 0;
	}

	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr));
		gap: 0.75rem;
		margin: 0;
	}

	dt {
		color: var(--muted);
		font-size: var(--text-xs);
	}

	dd {
		margin: 0;
		font-size: var(--text-lg);
		font-weight: var(--weight-bold);
		overflow-wrap: anywhere;
	}
</style>
