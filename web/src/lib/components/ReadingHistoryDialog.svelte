<script lang="ts">
	// My reads of one book: the past ones, adding one, changing and deleting.
	import {
		createRead,
		deleteRead,
		updateRead,
		type ReadFormat,
		type ReadInfo,
		type ReadStatus
	} from '../api/reviews';
	import { dateOfTimestamp, describeDates, formatDate, isValidDate } from '../dates';
	import { STATUS_LABELS } from '../history';
	import { readError } from '../reads';
	import Modal from './Modal.svelte';

	interface Props {
		workId: number;
		reads: ReadInfo[];
		/** Something changed: read the list again. */
		onchanged: () => Promise<void>;
		onclose: () => void;
	}

	let { workId, reads, onchanged, onclose }: Props = $props();

	let busy = $state(false);
	let error = $state<string | null>(null);
	/** Editing one read (null: none), or adding a past one. */
	let editingId = $state<number | null>(null);
	let adding = $state(false);
	let form = $state({ status: 'finished' as ReadStatus, started: '', finished: '', format: '' });

	function startForm(read: ReadInfo | null) {
		form = {
			status: read?.status ?? 'finished',
			started: read?.started_on ?? '',
			finished: read?.finished_on ?? '',
			format: read?.format_hint ?? ''
		};
		editingId = read?.id ?? null;
		adding = read === null;
		error = null;
	}

	function cancel() {
		editingId = null;
		adding = false;
		error = null;
	}

	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		error = null;
		try {
			await action();
			await onchanged();
		} catch (e) {
			error = readError(e);
		} finally {
			busy = false;
		}
	}

	/** The dates the chosen status allows, and what is wrong with them (or null). */
	function formProblem(): string | null {
		const { status, started, finished } = form;
		if (status === 'want') return null;
		if (started && !isValidDate(started)) return 'The start date is not a real date.';
		if (status !== 'reading') {
			if (status === 'finished' && !finished) return 'A finished book needs a finish date.';
			if (finished && !isValidDate(finished)) return 'The finish date is not a real date.';
			if (started && finished && finished < started)
				return 'The finish date is before the start date.';
		}
		return null;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const problem = formProblem();
		if (problem) {
			error = problem;
			return;
		}
		const { status } = form;
		const body = {
			status,
			started_on: status === 'want' ? null : form.started || null,
			finished_on: status === 'want' || status === 'reading' ? null : form.finished || null,
			format_hint: (form.format || null) as ReadFormat | null
		};
		await run(async () => {
			if (adding) await createRead(workId, body);
			else if (editingId !== null) await updateRead(editingId, body);
			cancel();
		});
	}

	function remove(read: ReadInfo) {
		void run(async () => {
			await deleteRead(read.id);
			if (editingId === read.id) cancel();
		});
	}
</script>

<Modal title="Reading history" {onclose}>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if reads.length === 0}
		<p class="muted">No reads yet.</p>
	{:else}
		<ul aria-label="Your reads of this book">
			{#each reads as read (read.id)}
				<li>
					{#if editingId === read.id}
						{@render readForm('Save')}
					{:else}
						<span class="status">{STATUS_LABELS[read.status]}</span>
						<span class="dates">
							{describeDates(read.started_on, read.finished_on) ||
								`Added ${formatDate(dateOfTimestamp(read.created_at))}`}
						</span>
						{#if read.format_hint}<span class="muted">{read.format_hint}</span>{/if}
						<span class="actions">
							<button
								class="btn secondary small"
								type="button"
								disabled={busy}
								onclick={() => startForm(read)}
							>
								Edit<span class="visually-hidden"> this read</span>
							</button>
							<button
								class="btn secondary small"
								type="button"
								disabled={busy}
								onclick={() => remove(read)}
							>
								Delete<span class="visually-hidden"> this read</span>
							</button>
						</span>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	{#if adding}
		{@render readForm('Add read')}
	{:else}
		<div>
			<button
				class="btn secondary small"
				type="button"
				disabled={busy}
				onclick={() => startForm(null)}
			>
				Add a past read…
			</button>
		</div>
	{/if}
</Modal>

{#snippet readForm(submitLabel: string)}
	<form class="readform" onsubmit={submit}>
		<label class="field">
			Status
			<select bind:value={form.status}>
				{#each Object.entries(STATUS_LABELS) as [value, label] (value)}
					<option {value}>{label}</option>
				{/each}
			</select>
		</label>
		{#if form.status !== 'want'}
			<label class="field">
				Started
				<input type="date" bind:value={form.started} />
			</label>
		{/if}
		{#if form.status === 'finished' || form.status === 'abandoned'}
			<label class="field">
				{form.status === 'finished' ? 'Finished' : 'Gave up on'}
				<input type="date" bind:value={form.finished} />
			</label>
		{/if}
		<label class="field">
			Format
			<select bind:value={form.format}>
				<option value="">Not said</option>
				<option value="ebook">Ebook</option>
				<option value="audiobook">Audiobook</option>
			</select>
		</label>
		<div class="row">
			<button class="btn small" type="submit" disabled={busy}>{submitLabel}</button>
			<button class="btn secondary small" type="button" onclick={cancel}>Cancel</button>
		</div>
	</form>
{/snippet}

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.25rem 0.75rem;
		padding: 0.4rem 0;
	}

	li + li {
		border-top: 1px solid var(--border);
	}

	.actions {
		margin-left: auto;
		display: flex;
		gap: 0.4rem;
	}

	.status {
		font-weight: var(--weight-bold);
		font-size: var(--text-sm);
	}

	.dates {
		font-variant-numeric: tabular-nums;
	}

	.readform {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem 1rem;
		align-items: end;
		width: 100%;
	}
</style>
