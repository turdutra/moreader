<script lang="ts">
	// A row of small covers that scrolls sideways: "Similar books" and "For you" (ADR 0027).
	// Without books there is no row at all.
	import { resolve } from '$app/paths';
	import type { ExternalBook, SimilarBook } from '../api/similar';
	import { joinText } from '../format';
	import { t } from '../i18n/index.svelte';
	import { externalKey, ownCover } from '../similar';
	import Cover from './Cover.svelte';
	import ExternalBookDialog from './ExternalBookDialog.svelte';

	interface Props {
		/** Also names the section for screen readers. */
		heading: string;
		id: string;
		items: SimilarBook[];
	}

	let { heading, id, items }: Props = $props();

	let opened = $state.raw<ExternalBook | null>(null);
	// What a later answer says about the same book; an answer without it does not close the dialog.
	const open = $derived<ExternalBook | null>(
		items.find(
			(i) => opened !== null && i.external && externalKey(i.external) === externalKey(opened)
		)?.external ?? opened
	);

	/** What one entry shows. */
	function view(item: SimilarBook) {
		const book = (item.work ?? item.external)!;
		const authors = item.work ? item.work.authors.map((a) => a.name) : item.external!.authors;
		const because = item.because[0]
			? t('common.becauseYouLiked', { title: item.because[0].title })
			: null;
		const away = item.work ? null : t('common.notInLibrary');
		const by = joinText(authors);
		const name = by ? t('common.byline', { title: book.title, author: by }) : book.title;
		const cover = item.work ? null : ownCover(item.external!.cover_url);
		return {
			cover,
			title: book.title,
			by,
			because,
			away,
			label: [name, away, because].filter(Boolean).join('. ')
		};
	}
</script>

{#snippet body(item: SimilarBook, v: ReturnType<typeof view>)}
	{#if item.work}
		<Cover
			workId={item.work.id}
			title={v.title}
			by={v.by}
			hasCover={item.work.cover_url !== null && item.work.cover_url !== undefined}
		/>
	{:else}
		<Cover src={v.cover} title={v.title} by={v.by} hasCover={v.cover !== null} />
	{/if}
	<span class="title">{v.title}</span>
	{#if v.away}<span class="note muted">{v.away}</span>{/if}
	{#if v.because}<span class="note muted">{v.because}</span>{/if}
{/snippet}

{#if items.length > 0}
	<section class="book-row" aria-labelledby={id} data-testid={id}>
		<h2 {id}>{heading}</h2>
		<ul>
			{#each items as item (item.work ? `w${item.work.id}` : externalKey(item.external!))}
				{const v = $derived(view(item))}
				<li>
					{#if item.work}
						<a
							class="entry"
							href={resolve('/works/[id]', { id: String(item.work.id) })}
							aria-label={v.label}
						>
							{@render body(item, v)}
						</a>
					{:else}
						<button
							class="entry"
							type="button"
							aria-haspopup="dialog"
							aria-label={v.label}
							onclick={() => (opened = item.external!)}
						>
							{@render body(item, v)}
						</button>
					{/if}
				</li>
			{/each}
		</ul>
	</section>
{/if}
{#if open}
	<ExternalBookDialog book={open} onclose={() => (opened = null)} />
{/if}

<style>
	.book-row {
		min-width: 0;
		margin-bottom: 1.75rem;
	}

	ul {
		display: flex;
		gap: 1rem;
		list-style: none;
		margin: 0;
		/* Room for the focus ring, which the scrolling box would clip. */
		padding: 4px 4px 0.5rem;
		overflow-x: auto;
		scroll-snap-type: x proximity;
	}

	li {
		flex: 0 0 7rem;
		scroll-snap-align: start;
	}

	.entry {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.25rem;
		width: 100%;
		padding: 0;
		border: 0;
		border-radius: 8px;
		background: transparent;
		color: inherit;
		font: inherit;
		text-align: left;
		text-decoration: none;
		cursor: pointer;
	}

	.entry:hover .title {
		color: var(--accent);
	}

	.title,
	.note {
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
		line-height: 1.25;
	}

	.title {
		font-weight: 600;
		font-size: var(--text-sm);
		margin-top: 0.35rem;
	}

	.note {
		font-size: var(--text-xs);
	}
</style>
