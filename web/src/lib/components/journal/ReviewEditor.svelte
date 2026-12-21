<script lang="ts">
	// Writing a review in the Journal: stars and text, in place. For a book with no read yet it
	// also asks when it was read. What is typed is a draft (journal/drafts.ts) until it is saved
	// or discarded.
	import { untrack } from 'svelte';
	import { monthName } from '../../dates';
	import { t } from '../../i18n/index.svelte';
	import { sameReview, type ReviewDraft, type ReviewState } from '../../journal/drafts';
	import { monthsOf, yearsBack } from '../../journal/timeline';
	import StarRating from '../StarRating.svelte';
	import Stars from '../Stars.svelte';

	const MAX_BODY = 20000;

	export interface Written {
		rating: number | null;
		body: string;
		/** Only when asked: the month it was read, or null for "I don't remember". */
		when: { year: number; month: number } | null;
	}

	interface Props {
		title: string;
		/** The review as it is saved now. */
		saved?: ReviewState | null;
		/** What was typed before and not saved. */
		draft?: ReviewDraft | null;
		/** It changed somewhere else since writing started: its text now. */
		elsewhere?: ReviewState | null;
		/** Ask "When did you read it?". */
		askWhen?: boolean;
		busy?: boolean;
		error?: string | null;
		/** The draft to keep, or null when there is nothing unsaved. */
		ondraft?: (draft: ReviewDraft | null) => void;
		onsave: (written: Written) => void;
		/** Close and discard what was typed. */
		oncancel: () => void;
		ondelete?: () => void;
	}

	let {
		title,
		saved = null,
		draft = null,
		elsewhere = null,
		askWhen = false,
		busy = false,
		error = null,
		ondraft,
		onsave,
		oncancel,
		ondelete
	}: Props = $props();

	const from = untrack(() => draft ?? saved);
	let stars = $state(from?.rating ?? 0);
	let text = $state(from?.body ?? '');
	const now = new Date();
	let remember = $state(untrack(() => draft?.remember ?? true));
	let year = $state(untrack(() => draft?.year ?? now.getFullYear()));
	let month = $state(untrack(() => draft?.month ?? now.getMonth() + 1));
	const months = $derived(monthsOf(year, now));
	const empty = $derived(stars === 0 && text.trim() === '');
	const dirty = $derived(!sameReview({ rating: stars || null, body: text }, saved));
	let confirming = $state(false);
	/** The other version, as long as the editor does not already say the same. */
	const other = $derived(
		elsewhere && !sameReview(elsewhere, { rating: stars || null, body: text }) ? elsewhere : null
	);

	$effect(() => {
		const next = { rating: stars || null, body: text, remember, year, month };
		const changed = dirty;
		untrack(() =>
			// The base is the version writing started from: kept for as long as the draft is.
			ondraft?.(changed ? { ...next, base: draft ? draft.base : saved } : null)
		);
	});

	function submit(event: Event) {
		event.preventDefault();
		if (empty) return;
		onsave({
			rating: stars === 0 ? null : stars,
			body: text.trim(),
			when: askWhen && remember ? { year, month: Math.min(month, months.length) } : null
		});
	}

	function cancel() {
		if (dirty) confirming = true;
		else oncancel();
	}

	function takeSaved() {
		stars = other?.rating ?? 0;
		text = other?.body ?? '';
	}

	/** The cursor goes to the text when the editor opens. */
	function focus(node: HTMLTextAreaElement) {
		node.focus({ preventScroll: true });
	}
</script>

<form class="editor" onsubmit={submit} aria-label={t('web.journal.editorFor', { title })}>
	{#if other}
		<div class="alert warning" role="alert" data-testid="changed-elsewhere">
			<p>{t('web.journal.changedElsewhere')}</p>
			{#if other.rating}<Stars halfStars={other.rating} />{/if}
			{#if other.body}<p class="other">{other.body}</p>{/if}
			<button class="btn small secondary" type="button" onclick={takeSaved}>
				{t('web.journal.useSaved')}
			</button>
		</div>
	{/if}
	{#if askWhen}
		<fieldset>
			<legend>{t('web.journal.whenRead')}</legend>
			<label class="check">
				<input type="radio" checked={remember} onchange={() => (remember = true)} />
				{t('web.journal.monthYear')}
			</label>
			<span class="row">
				<label>
					<span class="visually-hidden">{t('web.journal.month')}</span>
					<select bind:value={month} disabled={!remember}>
						{#each months as m (m)}
							<option value={m}>{monthName(m)}</option>
						{/each}
					</select>
				</label>
				<label>
					<span class="visually-hidden">{t('common.year')}</span>
					<select bind:value={year} disabled={!remember}>
						{#each yearsBack(now) as y (y)}
							<option value={y}>{y}</option>
						{/each}
					</select>
				</label>
			</span>
			<label class="check">
				<input type="radio" checked={!remember} onchange={() => (remember = false)} />
				{t('web.journal.dontRemember')}
			</label>
		</fieldset>
	{/if}
	<StarRating
		value={stars}
		onpick={(n) => (stars = n === stars ? 0 : n)}
		disabled={busy}
		label={t('common.yourRating', { title })}
	/>
	<label class="field">
		<span class="visually-hidden">{t('common.yourReview')}</span>
		<textarea
			rows="5"
			maxlength={MAX_BODY}
			placeholder={t('common.reviewPlaceholder')}
			bind:value={text}
			disabled={busy}
			{@attach focus}></textarea>
	</label>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if confirming}
		<div class="row" role="group" aria-label={t('web.journal.discardQuestion')}>
			<span>{t('web.journal.discardQuestion')}</span>
			<button class="btn small danger" type="button" onclick={oncancel}>
				{t('web.journal.discard')}
			</button>
			<button class="btn small secondary" type="button" onclick={() => (confirming = false)}>
				{t('web.journal.keepWriting')}
			</button>
		</div>
	{:else}
		<div class="row">
			<button class="btn small" type="submit" disabled={busy || empty}>{t('common.save')}</button>
			<button class="btn small secondary" type="button" onclick={cancel}>
				{t('common.cancel')}
			</button>
			{#if ondelete}
				<button class="btn small secondary delete" type="button" disabled={busy} onclick={ondelete}>
					{t('common.deleteReview')}
				</button>
			{/if}
		</div>
	{/if}
</form>

<style>
	.editor {
		display: grid;
		gap: 0.6rem;
		justify-items: stretch;
	}

	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		align-items: center;
		margin: 0;
		padding: 0.5rem 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	.check {
		display: inline-flex;
		gap: 0.35rem;
		align-items: center;
	}

	.other {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		max-height: 8rem;
		overflow-y: auto;
	}

	textarea {
		width: 100%;
		resize: vertical;
		line-height: 1.5;
	}

	.delete {
		margin-left: auto;
	}
</style>
