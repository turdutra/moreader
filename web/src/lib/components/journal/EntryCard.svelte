<script lang="ts">
	// One entry of the Journal: the book, when it was read, my stars and review (expand, edit in
	// place, or "Write a review") and its clippings.
	import { resolve } from '$app/paths';
	import type { ClippingPreview, JournalWork } from '../../api/journal';
	import type { ReviewInfo } from '../../api/reviews';
	import { isLongReview } from '../../bookPage';
	import { groupCredits, joinNames } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import FinishDates from './FinishDates.svelte';
	import type { ReviewDraft, ReviewState } from '../../journal/drafts';
	import { reviewState } from '../../journal/drafts';
	import { hasText } from '../../journal/timeline';
	import Cover from '../Cover.svelte';
	import Stars from '../Stars.svelte';
	import type { ReadInfo } from '../../api/reviews';
	import type { FinishForm } from '../../journal/finish';
	import ClippingsRow from './ClippingsRow.svelte';
	import ReviewEditor, { type Written } from './ReviewEditor.svelte';

	interface Props {
		/** The element id (`read-<id>`), for the deep link. */
		id: string;
		work: JournalWork;
		/** Dates, status and format, already worded. */
		meta: string[];
		review: ReviewInfo | null;
		/** The book has a review (on this entry or another): no "Write a review". */
		hasReview: boolean;
		clippings: number;
		previews?: ClippingPreview[];
		/** The clipping the search found. */
		matched?: ClippingPreview | null;
		/** The entry a link points at: highlighted, unfolded. */
		target?: boolean;
		editing?: boolean;
		/** A book with no read: the editor asks when it was read. */
		askWhen?: boolean;
		percent?: number | null;
		busy?: boolean;
		error?: string | null;
		/** What was typed for this book and not saved. */
		draft?: ReviewDraft | null;
		/** The review changed somewhere else while being written. */
		elsewhere?: ReviewState | null;
		ondraft?: (draft: ReviewDraft | null) => void;
		ondiscard?: () => void;
		onedit: () => void;
		onsave: (written: Written) => void;
		oncancel: () => void;
		ondelete?: () => void;
		/** The read whose dates the card shows and edits; null: a review without one. Left out: none. */
		finish?: ReadInfo | null;
		onfinish?: (form: FinishForm) => Promise<void>;
	}

	let {
		id,
		work,
		meta,
		review,
		hasReview,
		clippings,
		previews = [],
		matched = null,
		target = false,
		editing = false,
		askWhen = false,
		percent = null,
		busy = false,
		error = null,
		draft = null,
		elsewhere = null,
		ondraft,
		ondiscard,
		onedit,
		onsave,
		oncancel,
		ondelete,
		finish,
		onfinish
	}: Props = $props();

	let unfolded = $state(false);
	const expanded = $derived(unfolded || target);
	const byline = $derived.by(() => {
		const groups = groupCredits(work.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : work.authors);
	});
	const bookHref = $derived(resolve('/works/[id]', { id: String(work.id) }));
</script>

<article {id} class={['entry card', { target }]} data-testid="journal-entry">
	<!-- A book whose files are gone has no page to link to. -->
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
	<svelte:element
		this={work.gone ? 'span' : 'a'}
		class="thumb"
		href={work.gone ? undefined : bookHref}
		tabindex={work.gone ? undefined : -1}
		aria-hidden="true"
	>
		<Cover
			workId={work.id}
			title={work.title}
			hasCover={work.cover_url !== null && work.cover_url !== undefined}
		/>
	</svelte:element>
	<div class="body">
		<h3>
			{#if work.gone}{work.title}{:else}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
				<a href={bookHref}>{work.title}</a>
			{/if}
		</h3>
		{#if work.gone}<p class="muted by">{t('web.journal.gone')}</p>{/if}
		{#if byline}<p class="muted by">{byline}</p>{/if}
		{#if finish !== undefined && onfinish}
			<FinishDates read={finish} onsave={onfinish} />
		{/if}
		{#if meta.length > 0}
			<p class="meta">
				{#each meta as part (part)}<span>{part}</span>{/each}
			</p>
		{/if}
		{#if percent !== null}
			<p class="progress">
				<progress max="100" value={percent} aria-label={work.title}></progress>
				<span class="muted">{Math.round(percent)}%</span>
			</p>
		{/if}

		{#if editing}
			<ReviewEditor
				title={work.title}
				saved={reviewState(review)}
				{draft}
				{elsewhere}
				{ondraft}
				{askWhen}
				{busy}
				{error}
				{onsave}
				{oncancel}
				ondelete={review ? ondelete : undefined}
			/>
		{:else}
			{#if draft && (review || !hasReview)}
				<p class="actions draft" data-testid="draft">
					<span class="muted">{t('web.journal.unsavedDraft')}</span>
					<button class="link" type="button" onclick={onedit}>
						{t('web.journal.continueWriting')}
					</button>
					<button class="link" type="button" onclick={ondiscard}>
						{t('web.journal.discard')}
					</button>
				</p>
			{/if}
			{#if review?.rating_half_stars}
				<p class="stars"><Stars halfStars={review.rating_half_stars} /></p>
			{/if}
			{#if review && hasText(review)}
				<!-- Plain text only: never {@html}. Line breaks come from the CSS. -->
				<p class={['review', !expanded && isLongReview(review.body) && 'folded']}>{review.body}</p>
			{/if}
			<p class="actions">
				{#if review && hasText(review) && isLongReview(review.body)}
					<button
						class="link"
						type="button"
						aria-expanded={expanded}
						onclick={() => (unfolded = !unfolded)}
					>
						{expanded ? t('common.showLess') : t('common.showAll')}
					</button>
				{/if}
				{#if review}
					<button class="link" type="button" onclick={onedit}>
						✎ {t('common.editReview')}
					</button>
				{:else if !hasReview}
					<button class="link" type="button" onclick={onedit}>
						{t('web.journal.writeReview')}
					</button>
				{/if}
			</p>
		{/if}

		{#if clippings > 0}
			<ClippingsRow workId={work.id} count={clippings} {previews} {matched} />
		{/if}
	</div>
</article>

<style>
	.entry {
		display: flex;
		gap: 0.9rem;
		align-items: flex-start;
		margin: 0;
		padding: 0.8rem 1rem;
		scroll-margin: 6rem 0;
	}

	.entry.target {
		border-color: var(--accent);
		box-shadow: 0 0 0 2px var(--accent);
	}

	.thumb {
		flex: 0 0 3.6rem;
	}

	.body {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 0.3rem;
		justify-items: stretch;
	}

	h3 {
		margin: 0;
		overflow-wrap: anywhere;
	}

	h3 a {
		color: inherit;
		text-decoration: none;
	}

	h3 a:hover {
		color: var(--accent);
	}

	p {
		margin: 0;
	}

	.by,
	.meta {
		font-size: var(--text-sm);
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.9rem;
		font-variant-numeric: tabular-nums;
	}

	.progress {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		font-size: var(--text-sm);
	}

	progress {
		width: min(14rem, 100%);
		accent-color: var(--accent);
	}

	.review {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		max-width: 65ch;
	}

	.folded {
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1rem;
	}

	.link {
		border: 0;
		background: none;
		padding: 0;
		color: var(--accent);
		cursor: pointer;
		font-size: var(--text-sm);
	}
</style>
