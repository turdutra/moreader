<script lang="ts">
	// Writing a review in the Journal: stars and text, in place. For a book with no read yet it
	// also asks when it was read.
	import { untrack } from 'svelte';
	import { monthName } from '../../dates';
	import { t } from '../../i18n/index.svelte';
	import { monthsOf, yearsBack } from '../../journal/timeline';
	import StarRating from '../StarRating.svelte';

	const MAX_BODY = 20000;

	export interface Written {
		rating: number | null;
		body: string;
		/** Only when asked: the month it was read, or null for "I don't remember". */
		when: { year: number; month: number } | null;
	}

	interface Props {
		title: string;
		rating?: number | null;
		body?: string;
		/** Ask "When did you read it?". */
		askWhen?: boolean;
		busy?: boolean;
		error?: string | null;
		onsave: (written: Written) => void;
		oncancel: () => void;
		ondelete?: () => void;
	}

	let {
		title,
		rating = null,
		body = '',
		askWhen = false,
		busy = false,
		error = null,
		onsave,
		oncancel,
		ondelete
	}: Props = $props();

	let stars = $state(untrack(() => rating ?? 0));
	let text = $state(untrack(() => body));
	let remember = $state(true);
	const now = new Date();
	let year = $state(now.getFullYear());
	let month = $state(now.getMonth() + 1);
	const months = $derived(monthsOf(year, now));
	const empty = $derived(stars === 0 && text.trim() === '');

	function submit(event: Event) {
		event.preventDefault();
		if (empty) return;
		onsave({
			rating: stars === 0 ? null : stars,
			body: text.trim(),
			when: askWhen && remember ? { year, month: Math.min(month, months.length) } : null
		});
	}

	/** The cursor goes to the text when the editor opens. */
	function focus(node: HTMLTextAreaElement) {
		node.focus({ preventScroll: true });
	}
</script>

<form class="editor" onsubmit={submit} aria-label={t('web.journal.editorFor', { title })}>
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
	<div class="row">
		<button class="btn small" type="submit" disabled={busy || empty}>{t('common.save')}</button>
		<button class="btn small secondary" type="button" onclick={oncancel}>
			{t('common.cancel')}
		</button>
		{#if ondelete}
			<button class="btn small secondary delete" type="button" disabled={busy} onclick={ondelete}>
				{t('common.deleteReview')}
			</button>
		{/if}
	</div>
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

	textarea {
		width: 100%;
		resize: vertical;
		line-height: 1.5;
	}

	.delete {
		margin-left: auto;
	}
</style>
