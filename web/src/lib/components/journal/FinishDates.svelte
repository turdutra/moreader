<script lang="ts">
	// The finish line of a Journal card; a tap opens the editor of the dates in place.
	import type { ReadInfo } from '../../api/reviews';
	import { monthName, todayLocal } from '../../dates';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { monthsOf, yearsBack } from '../../journal/timeline';
	import {
		abandonedLine,
		finishError,
		finishForm,
		finishLine,
		type FinishForm
	} from '../../journal/finish';

	interface Props {
		/** The read, or null for a review without one. */
		read: ReadInfo | null;
		onsave: (form: FinishForm) => Promise<void>;
	}

	let { read, onsave }: Props = $props();

	const today = todayLocal();
	let form = $state<FinishForm | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);
	const abandoned = $derived(read?.status === 'abandoned');
	const line = $derived(read && abandoned ? abandonedLine(read) : finishLine(read));
	const label = $derived(abandoned ? t('common.abandonedOnLabel') : t('common.finishedOnLabel'));

	/** A year's months end with today's: a later one is brought back. */
	function setMonth(year: number, month: number) {
		if (!form) return;
		const last = monthsOf(year).length;
		form.month = `${year}-${String(Math.min(month, last)).padStart(2, '0')}`;
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (!form || busy) return;
		error = finishError(form, today);
		if (error) return;
		busy = true;
		try {
			await onsave($state.snapshot(form));
			form = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

{#if !form}
	<p class="finish">
		<button
			type="button"
			class={['line', { missing: line === null }]}
			onclick={() => {
				error = null;
				form = finishForm(read, today);
			}}
		>
			{line ?? (abandoned ? t('common.addAbandonDate') : t('common.addFinishDate'))}
			<span aria-hidden="true">✎</span>
		</button>
	</p>
{:else}
	<form class="editor" onsubmit={save} aria-label={label} novalidate>
		<fieldset>
			<legend>{label}</legend>
			<label class="check">
				<input type="radio" bind:group={form.mode} value="day" />
				{t('common.exactDate')}
			</label>
			{#if form.mode === 'day'}
				<input type="date" max={today} bind:value={form.date} aria-label={label} />
			{/if}
			<label class="check">
				<input type="radio" bind:group={form.mode} value="month" />
				{t('common.monthAndYear')}
			</label>
			{#if form.mode === 'month'}
				<span class="row">
					<select
						aria-label={t('web.journal.month')}
						value={Number(form.month.slice(5, 7))}
						onchange={(e) =>
							setMonth(Number(form?.month.slice(0, 4)), Number(e.currentTarget.value))}
					>
						{#each monthsOf(Number(form.month.slice(0, 4))) as m (m)}
							<option value={m}>{monthName(m)}</option>
						{/each}
					</select>
					<select
						aria-label={t('common.year')}
						value={Number(form.month.slice(0, 4))}
						onchange={(e) =>
							setMonth(Number(e.currentTarget.value), Number(form?.month.slice(5, 7)))}
					>
						{#each yearsBack() as y (y)}
							<option value={y}>{y}</option>
						{/each}
					</select>
				</span>
			{/if}
			{#if !abandoned}
				<label class="check">
					<input type="radio" bind:group={form.mode} value="unknown" />
					{t('common.dontRemember')}
				</label>
			{/if}
		</fieldset>
		{#if form.mode !== 'unknown'}
			<label class="field">
				<span>{t('common.startedOnLabel')}</span>
				<input type="date" max={today} bind:value={form.started} />
			</label>
		{/if}
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		<div class="row">
			<button class="btn small" type="submit" disabled={busy}>{t('common.save')}</button>
			<button class="btn secondary small" type="button" onclick={() => (form = null)}>
				{t('common.cancel')}
			</button>
		</div>
	</form>
{/if}

<style>
	.finish {
		margin: 0;
	}

	.line {
		border: 0;
		background: none;
		padding: 0.1rem 0;
		color: var(--text);
		font-weight: 600;
		text-align: left;
		cursor: pointer;
		font-variant-numeric: tabular-nums;
	}

	.line.missing {
		color: var(--accent);
	}

	.editor {
		display: grid;
		gap: 0.5rem;
		justify-items: start;
	}

	fieldset {
		display: grid;
		gap: 0.35rem;
		justify-items: start;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	.check {
		display: inline-flex;
		gap: 0.4rem;
		align-items: center;
	}
</style>
