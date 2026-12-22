<script lang="ts">
	// "12 clippings" on a book's card, with up to three small previews: a tap opens the book's
	// clippings. While searching, the clipping that matched is shown under it and opens at it.
	import type { ClippingPreview } from '../../api/journal';
	import { formatClock } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { clippingsHref } from '../../journal/url';
	import ClippingCrop from './ClippingCrop.svelte';

	interface Props {
		workId: number;
		count: number;
		previews: ClippingPreview[];
		matched?: ClippingPreview | null;
	}

	let { workId, count, previews, matched = null }: Props = $props();

	function label(c: ClippingPreview): string {
		if (c.text) return c.text;
		if (c.kind === 'moment' && typeof c.position_s === 'number') {
			return `▶ ${formatClock(c.position_s)}`;
		}
		if (typeof c.page_index === 'number') return t('common.page', { page: c.page_index + 1 });
		return t(`web.clippings.kind.${c.kind}`);
	}

	/** A page or region of a comic or PDF has a picture. */
	const pictured = (c: ClippingPreview) =>
		(c.kind === 'page' || c.kind === 'region') &&
		(c.item_kind === 'comic' || c.item_kind === 'pdf') &&
		typeof c.item_id === 'number';
</script>

<div class="clippings" data-testid="entry-clippings">
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
	<a class="row" href={clippingsHref(workId)}>
		<span class="count">{t('web.clippings.count', { count })}</span>
		{#each previews as c (c.id)}
			<span class={['preview', { picture: pictured(c) }]}>
				{#if pictured(c)}
					<ClippingCrop clipping={{ ...c, work_id: workId, updated_at: c.created_at }} label="" />
				{:else}
					<span class="words">{label(c)}</span>
				{/if}
			</span>
		{/each}
		<span aria-hidden="true">→</span>
	</a>
	{#if matched}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
		<a class="matched" href={clippingsHref(workId, { clipping: matched.id })}>
			{matched.text ?? matched.note ?? label(matched)}
			{#if matched.note && matched.text}<span class="muted"> · {matched.note}</span>{/if}
		</a>
	{/if}
</div>

<style>
	.clippings {
		display: grid;
		gap: 0.35rem;
	}

	a {
		color: var(--text);
		text-decoration: none;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
		font-size: var(--text-sm);
	}

	.count {
		color: var(--accent);
		font-weight: 600;
	}

	.preview {
		max-width: 12rem;
		padding: 0.1rem 0.5rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--surface);
		font-size: var(--text-xs);
	}

	.picture {
		width: 3rem;
		max-height: 4rem;
		padding: 0;
		overflow: hidden;
	}

	.words {
		display: block;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.matched {
		border-left: 3px solid var(--accent);
		padding-left: 0.6rem;
		overflow-wrap: anywhere;
		font-size: var(--text-sm);
	}
</style>
