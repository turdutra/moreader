<script lang="ts">
	// The numbers of a year above the timeline, with the reading goal; "Show stats" opens the
	// charts in place.
	import { getJournalSummary, putReadingGoal, type JournalSummary } from '../../api/journal';
	import { errorMessage } from '../../format';
	import { intlLocale, t } from '../../i18n/index.svelte';
	import Lazy from '../Lazy.svelte';

	interface Props {
		year: number;
		expanded: boolean;
		ontoggle: () => void;
		/** Grows when reads or reviews change, to count again. */
		version?: number;
	}

	let { year, expanded, ontoggle, version = 0 }: Props = $props();

	let summary = $state<JournalSummary | null>(null);
	let error = $state<string | null>(null);
	let editing = $state(false);
	let goalText = $state('');
	let saving = $state(false);

	$effect(() => {
		const wanted = year;
		void version;
		let current = true;
		getJournalSummary(wanted).then(
			(s) => {
				if (!current) return;
				summary = s;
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

	const number = (n: number) => n.toLocaleString(intlLocale(), { maximumFractionDigits: 1 });
	const goal = $derived(summary?.goal ?? null);

	function editGoal() {
		goalText = goal === null ? '' : String(goal);
		editing = true;
	}

	async function saveGoal(event: Event) {
		event.preventDefault();
		if (saving || !summary) return;
		const books = goalText.trim() === '' ? null : Math.round(Number(goalText));
		if (books !== null && !(books >= 1 && books <= 10000)) return;
		saving = true;
		try {
			await putReadingGoal(summary.year, books);
			summary = { ...summary, goal: books };
			editing = false;
			error = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			saving = false;
		}
	}
</script>

<section
	class="strip card"
	aria-label={t('web.journal.statsOf', { year })}
	data-testid="stats-strip"
>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	<dl>
		<div>
			<dt>{t('web.stats.booksFinished')}</dt>
			<dd data-testid="strip-finished">{summary ? number(summary.books_finished) : '…'}</dd>
		</div>
		<div>
			<dt>{t('web.stats.hours')}</dt>
			<dd>{summary ? number(summary.hours_listened) : '…'}</dd>
		</div>
		<div>
			<dt>{t('common.hoursRead')}</dt>
			<dd>{summary ? number(summary.hours_read) : '…'}</dd>
		</div>
		<div>
			<dt>{t('common.pagesRead')}</dt>
			<dd>{summary ? number(summary.pages_read) : '…'}</dd>
		</div>
		<div>
			<dt>{t('web.stats.average')}</dt>
			<dd>
				{summary
					? typeof summary.average_rating === 'number'
						? `${number(summary.average_rating)} ★`
						: '—'
					: '…'}
			</dd>
		</div>
	</dl>

	<div class="row foot">
		{#if editing}
			<form class="row" onsubmit={saveGoal}>
				<label class="field inline">
					<span>{t('web.journal.goalLabel', { year })}</span>
					<input type="number" min="1" max="10000" bind:value={goalText} />
				</label>
				<button class="btn small" type="submit" disabled={saving}>{t('common.save')}</button>
				<button class="btn small secondary" type="button" onclick={() => (editing = false)}>
					{t('common.cancel')}
				</button>
			</form>
		{:else if summary}
			<span class="goal">
				{#if goal !== null}
					<span>{t('web.journal.goalProgress', { done: summary.distinct_works, goal })}</span>
					<progress
						max={goal}
						value={Math.min(summary.distinct_works, goal)}
						aria-label={t('web.journal.goalLabel', { year })}
					></progress>
				{/if}
				<button class="link" type="button" onclick={editGoal}>
					{goal === null ? t('web.journal.setGoal') : t('common.edit')}
				</button>
			</span>
		{/if}
		<button class="btn secondary small" type="button" aria-expanded={expanded} onclick={ontoggle}>
			{expanded ? t('web.journal.hideStats') : t('web.journal.showStats')}
		</button>
	</div>

	{#if expanded}
		<Lazy load={() => import('./StatsCharts.svelte')} props={{ year }} />
	{/if}
</section>

<style>
	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(7rem, 1fr));
		gap: 0.75rem;
		margin: 0;
	}

	dt {
		color: var(--muted);
		font-size: var(--text-xs);
	}

	dd {
		margin: 0;
		font-size: var(--text-xl);
		font-weight: var(--weight-bold);
		font-variant-numeric: tabular-nums;
	}

	.foot {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		align-items: center;
		gap: 0.5rem 1rem;
		margin-top: 0.75rem;
	}

	.goal {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
		font-size: var(--text-sm);
	}

	progress {
		width: 8rem;
		accent-color: var(--accent);
	}

	.link {
		border: 0;
		background: none;
		padding: 0;
		color: var(--accent);
		cursor: pointer;
	}

	input {
		width: 6rem;
	}
</style>
