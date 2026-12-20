<script lang="ts">
	import { untrack } from 'svelte';
	import { ApiError } from '../api/client';
	import {
		createRead,
		deleteMyReview,
		deleteRead,
		getMyReview,
		listMyReadsOfWork,
		listPublicReviews,
		putMyReview,
		updateRead,
		type PublicReviewInfo,
		type ReadFormat,
		type ReadInfo,
		type ReadStatus,
		type ReviewInfo
	} from '../api/reviews';
	import { describeDates, formatDate, isValidDate, todayLocal, dateOfTimestamp } from '../dates';
	import { errorMessage } from '../format';
	import { STATUS_LABELS } from '../history';
	import Stars from './Stars.svelte';
	import StarRating from './StarRating.svelte';

	interface Props {
		workId: number;
		title: string;
	}

	let { workId, title }: Props = $props();

	const MAX_BODY = 20000;

	let loading = $state(true);
	let loadError = $state<string | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);

	let review = $state<ReviewInfo | null>(null);
	let reads = $state<ReadInfo[]>([]);
	let others = $state<PublicReviewInfo[]>([]);

	// The review text being written (saved with the button), and its flags.
	let draft = $state('');
	let draftPrivate = $state(false);
	let previewing = $state(false);
	let saved = $state(false);

	// Editing one read (null: none) and the form for adding a past one.
	let editingId = $state<number | null>(null);
	let form = $state({ status: 'finished' as ReadStatus, started: '', finished: '', format: '' });
	let adding = $state(false);

	const open = $derived(reads.find((r) => r.status === 'want' || r.status === 'reading') ?? null);
	const dirty = $derived(
		draft.trim() !== (review?.body ?? '') || draftPrivate !== (review?.private ?? false)
	);

	function adopt(next: ReviewInfo | null) {
		review = next;
		draft = next?.body ?? '';
		draftPrivate = next?.private ?? false;
	}

	$effect(() => {
		const id = workId;
		let current = true;
		loading = true;
		loadError = null;
		untrack(() => {
			review = null;
			reads = [];
			others = [];
			editingId = null;
			adding = false;
		});
		(async () => {
			try {
				const [mine, myReads, theirs] = await Promise.all([
					getMyReview(id),
					listMyReadsOfWork(id),
					listPublicReviews(id)
				]);
				if (!current) return;
				adopt(mine);
				reads = myReads;
				others = theirs;
			} catch (e) {
				if (current) loadError = errorMessage(e);
			} finally {
				if (current) loading = false;
			}
		})();
		return () => {
			current = false;
		};
	});

	/** Run a change; show its error, and stop the buttons from being used twice. */
	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		error = null;
		saved = false;
		try {
			await action();
		} catch (e) {
			error = conflictText(e);
		} finally {
			busy = false;
		}
	}

	// ---- rating and review

	async function setRating(halfStars: number) {
		await run(async () => {
			const body = review?.body ?? '';
			if (halfStars === 0 && body === '') {
				if (review) await deleteMyReview(workId);
				adopt(null);
				return;
			}
			const next = await putMyReview(workId, {
				rating_half_stars: halfStars === 0 ? null : halfStars,
				body,
				private: review?.private ?? false
			});
			review = next;
		});
	}

	async function saveReview() {
		await run(async () => {
			const body = draft.trim();
			if (body === '' && review?.rating_half_stars == null) {
				if (review) await deleteMyReview(workId);
				adopt(null);
			} else {
				adopt(
					await putMyReview(workId, {
						rating_half_stars: review?.rating_half_stars ?? null,
						body,
						private: draftPrivate
					})
				);
			}
			saved = true;
			previewing = false;
		});
	}

	async function removeReview() {
		await run(async () => {
			await deleteMyReview(workId);
			adopt(null);
		});
	}

	// ---- reads

	async function reload() {
		reads = await listMyReadsOfWork(workId);
	}

	async function markWant() {
		await run(async () => {
			if (open) await updateRead(open.id, { status: 'want' });
			else await createRead(workId, { status: 'want' });
			await reload();
		});
	}

	async function markReading() {
		await run(async () => {
			const today = todayLocal();
			if (open?.status === 'want')
				await updateRead(open.id, { status: 'reading', started_on: today });
			else if (!open) await createRead(workId, { status: 'reading', started_on: today });
			await reload();
		});
	}

	async function markFinished() {
		await run(async () => {
			const today = todayLocal();
			if (open) await updateRead(open.id, { status: 'finished', finished_on: today });
			else await createRead(workId, { status: 'finished', finished_on: today });
			await reload();
		});
	}

	async function markAbandoned() {
		if (!open) return;
		const id = open.id;
		await run(async () => {
			await updateRead(id, { status: 'abandoned', finished_on: todayLocal() });
			await reload();
		});
	}

	function startForm(read: ReadInfo | null) {
		form = {
			status: read?.status ?? 'finished',
			started: read?.started_on ?? '',
			finished: read?.finished_on ?? '',
			format: read?.format_hint ?? ''
		};
		editingId = read?.id ?? null;
		adding = read === null;
	}

	function cancelForm() {
		editingId = null;
		adding = false;
		error = null;
	}

	/** The dates the chosen status allows, and what is wrong with them (or null). */
	function formProblem(): string | null {
		const { status, started, finished } = form;
		if (status === 'want') return null;
		if (started && !isValidDate(started)) return 'The start date is not a real date.';
		if (status !== 'reading') {
			if (status === 'finished' && !finished) return 'A finished book needs a finish date.';
			if (finished && !isValidDate(finished)) return 'The finish date is not a real date.';
			if (started && finished && finished < started) {
				return 'The finish date is before the start date.';
			}
		}
		return null;
	}

	async function submitForm() {
		const problem = formProblem();
		if (problem) {
			error = problem;
			return;
		}
		const { status } = form;
		const started = status === 'want' ? null : form.started || null;
		const finished = status === 'want' || status === 'reading' ? null : form.finished || null;
		const format = (form.format || null) as ReadFormat | null;
		await run(async () => {
			if (adding) {
				await createRead(workId, {
					status,
					started_on: started,
					finished_on: finished,
					format_hint: format
				});
			} else if (editingId !== null) {
				await updateRead(editingId, {
					status,
					started_on: started,
					finished_on: finished,
					format_hint: format
				});
			}
			await reload();
			cancelForm();
		});
	}

	async function removeRead(read: ReadInfo) {
		await run(async () => {
			await deleteRead(read.id);
			await reload();
			if (editingId === read.id) cancelForm();
		});
	}

	function conflictText(e: unknown): string {
		return e instanceof ApiError && e.code === 'open_read_exists'
			? 'You already have this book on your list or in progress. Finish or remove that read first.'
			: errorMessage(e);
	}
</script>

<section class="panel" aria-labelledby="mine-h">
	<h2 id="mine-h">Your rating and reading</h2>

	{#if loading}
		<p class="muted" role="status">Loading…</p>
	{:else if loadError}
		<p class="alert" role="alert">{loadError}</p>
	{:else}
		{#if error}<p class="alert" role="alert">{error}</p>{/if}

		<div class="block">
			<h3 id="rate-h">Rating</h3>
			<StarRating
				value={review?.rating_half_stars ?? 0}
				onchange={setRating}
				disabled={busy}
				label={`Your rating of ${title}`}
			/>
			<p class="hint muted">
				Arrow keys change it by half a star. The rating is shared by the ebook and the audiobook.
			</p>
		</div>

		<div class="block">
			<h3>Reading</h3>
			<div class="row" role="group" aria-label="Mark this book">
				<button
					class="btn secondary small"
					type="button"
					aria-pressed={open?.status === 'want'}
					disabled={busy || open?.status === 'want'}
					onclick={markWant}
				>
					Want to read
				</button>
				<button
					class="btn secondary small"
					type="button"
					aria-pressed={open?.status === 'reading'}
					disabled={busy || open?.status === 'reading'}
					onclick={markReading}
				>
					Mark as reading
				</button>
				<button class="btn small" type="button" disabled={busy} onclick={markFinished}>
					Mark as finished
				</button>
				{#if open?.status === 'reading'}
					<button class="btn secondary small" type="button" disabled={busy} onclick={markAbandoned}>
						Give up
					</button>
				{/if}
			</div>

			{#if reads.length === 0}
				<p class="muted">No reads yet.</p>
			{:else}
				<ul class="reads" aria-label="Your reads of this book">
					{#each reads as read (read.id)}
						<li>
							{#if editingId === read.id}
								{@render readForm('Save')}
							{:else}
								<span class="status status-{read.status}">{STATUS_LABELS[read.status]}</span>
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
										onclick={() => removeRead(read)}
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
				<button
					class="btn secondary small"
					type="button"
					disabled={busy}
					onclick={() => startForm(null)}
				>
					Add a past read…
				</button>
			{/if}
		</div>

		<div class="block">
			<h3 id="review-h">Review</h3>
			<div class="tabs row" role="group" aria-label="Review editor mode">
				<button
					class={['btn small', previewing && 'secondary']}
					type="button"
					aria-pressed={!previewing}
					onclick={() => (previewing = false)}
				>
					Write
				</button>
				<button
					class={['btn small', !previewing && 'secondary']}
					type="button"
					aria-pressed={previewing}
					onclick={() => (previewing = true)}
				>
					Preview
				</button>
			</div>

			{#if previewing}
				<!-- Plain text only: never {@html}. Line breaks come from the CSS. -->
				<div class="preview" aria-live="polite">
					{#if draft.trim() === ''}
						<span class="muted">Nothing to preview.</span>
					{:else}
						<p class="plain">{draft.trim()}</p>
					{/if}
				</div>
			{:else}
				<label class="visually-hidden" for="review-body">Your review of {title}</label>
				<textarea
					id="review-body"
					rows="6"
					maxlength={MAX_BODY}
					placeholder="What did you think? Plain text; blank lines separate paragraphs."
					bind:value={draft}
					disabled={busy}></textarea>
			{/if}
			<p class="hint muted">{draft.length} / {MAX_BODY}</p>

			<label class="check">
				<input type="checkbox" bind:checked={draftPrivate} disabled={busy} />
				Private: only I can see this review
			</label>

			<div class="row">
				<button class="btn" type="button" disabled={busy || !dirty} onclick={saveReview}>
					Save review
				</button>
				{#if review}
					<button class="btn secondary" type="button" disabled={busy} onclick={removeReview}>
						Delete review and rating
					</button>
				{/if}
				{#if saved}<span class="ok" role="status">Saved.</span>{/if}
			</div>
		</div>
	{/if}
</section>

{#if !loading && !loadError}
	<section class="panel" aria-labelledby="others-h">
		<h2 id="others-h">Reviews by other readers</h2>
		{#if others.length === 0}
			<p class="muted">Nobody else has shared a review of this book.</p>
		{:else}
			<ul class="others">
				{#each others as other (other.username + other.created_at)}
					<li>
						<div class="who">
							<strong>{other.username}</strong>
							{#if other.rating_half_stars}<Stars halfStars={other.rating_half_stars} />{/if}
							<span class="muted">{formatDate(dateOfTimestamp(other.updated_at))}</span>
						</div>
						{#if other.body}<p class="plain">{other.body}</p>{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</section>
{/if}

{#snippet readForm(submitLabel: string)}
	<form
		class="readform"
		onsubmit={(e) => {
			e.preventDefault();
			void submitForm();
		}}
	>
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
			<button class="btn secondary small" type="button" onclick={cancelForm}>Cancel</button>
		</div>
	</form>
{/snippet}

<style>
	.panel {
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		padding: 1rem 1.25rem;
		margin-bottom: 1.25rem;
	}

	.block {
		display: grid;
		gap: 0.6rem;
		margin-bottom: 1.25rem;
		justify-items: start;
	}

	.block > * {
		max-width: 100%;
	}

	h3 {
		margin: 0;
		font-size: 1rem;
	}

	.hint {
		margin: 0;
		font-size: 0.85rem;
	}

	.reads,
	.others {
		list-style: none;
		margin: 0;
		padding: 0;
		width: 100%;
	}

	.reads li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.25rem 0.75rem;
		padding: 0.4rem 0;
	}

	.reads li + li,
	.others li + li {
		border-top: 1px solid var(--border);
	}

	.actions {
		margin-left: auto;
		display: flex;
		gap: 0.4rem;
	}

	.status {
		font-weight: 600;
		font-size: 0.8rem;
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

	textarea {
		width: 100%;
		resize: vertical;
		font: inherit;
		line-height: 1.5;
	}

	.preview {
		width: 100%;
		min-height: 9rem;
		padding: 0.55rem 0.7rem;
		border: 1px dashed var(--border);
		border-radius: 8px;
	}

	.plain {
		margin: 0;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		max-width: 70ch;
	}

	.check {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.ok {
		color: var(--ok);
	}

	.readform {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem 1rem;
		align-items: end;
		padding: 0.6rem 0;
		width: 100%;
	}

	.others li {
		padding: 0.6rem 0;
	}

	.who {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.25rem 0.75rem;
		margin-bottom: 0.25rem;
	}
</style>
