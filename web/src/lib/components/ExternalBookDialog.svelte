<script lang="ts">
	// A suggested book that is not in the library (ADR 0027).
	import type { ExternalBook } from '../api/similar';
	import { joinText } from '../format';
	import { t } from '../i18n/index.svelte';
	import { anilistUrl, hardcoverUrl, ownCover } from '../similar';
	import Cover from './Cover.svelte';
	import Modal from './Modal.svelte';

	let { book, onclose }: { book: ExternalBook; onclose: () => void } = $props();

	const cover = $derived(ownCover(book.cover_url));
	const byline = $derived(joinText(book.authors));
	// Each provider's link only to its own site.
	const link = $derived.by(() => {
		const provider = book.provider ?? 'hardcover';
		if (provider === 'anilist') {
			const href = anilistUrl(book.url);
			return href ? { href, label: t('common.seeOnAniList') } : null;
		}
		const href = provider === 'hardcover' ? hardcoverUrl(book.url) : null;
		return href ? { href, label: t('common.seeOnHardcover') } : null;
	});
</script>

<Modal title={book.title} {onclose}>
	<div class="external">
		<div class="art">
			<Cover src={cover} title={book.title} by={byline} hasCover={cover !== null} eager />
		</div>
		<div class="info">
			{#if byline}<p>{byline}</p>{/if}
			{#if book.published_year}<p class="muted">{book.published_year}</p>{/if}
			<p class="muted">{t('common.notInLibrary')}</p>
			{#if link}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- another site -->
				<a class="btn" href={link.href} target="_blank" rel="noopener noreferrer">
					{link.label}
				</a>
			{/if}
		</div>
		{#if book.description}
			<!-- Plain text only: never {@html}. A long one scrolls with the dialog. -->
			<p class="description">{book.description}</p>
		{/if}
	</div>
</Modal>

<style>
	.external {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem;
		align-items: flex-start;
	}

	.art {
		width: 8rem;
	}

	.info {
		flex: 1 1 10rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	p {
		margin: 0 0 0.5rem;
	}

	.description {
		flex-basis: 100%;
		white-space: pre-line;
		overflow-wrap: anywhere;
	}
</style>
