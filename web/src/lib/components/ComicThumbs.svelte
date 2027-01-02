<script lang="ts">
	// The thumbnail strip of the comic reader: one small image per page, the current one marked.
	import { pageUrl, type ComicPage } from '../api/comics';
	import { t } from '../i18n/index.svelte';
	import { aspectRatioOf } from '../reader/comic';

	interface Props {
		itemId: number;
		/** The pages that are turned through. */
		pages: ComicPage[];
		/** Pages (0-based) on screen now. */
		current: number[];
		/** A right-to-left book lists its pages from the right. */
		rtl: boolean;
		reducedMotion?: boolean;
		onselect: (index: number) => void;
	}

	let { itemId, pages, current, rtl, reducedMotion = false, onselect }: Props = $props();

	const THUMB_WIDTH = 200;
	let strip: HTMLElement | undefined = $state();

	// Keep the current page in the middle of the strip.
	$effect(() => {
		const first = current[0];
		if (!strip || first === undefined) return;
		strip.querySelector<HTMLElement>(`[data-page="${first}"]`)?.scrollIntoView({
			inline: 'center',
			block: 'nearest',
			behavior: reducedMotion ? 'instant' : 'smooth'
		});
	});
</script>

<ul class="thumbs" bind:this={strip} dir={rtl ? 'rtl' : 'ltr'} aria-label={t('web.comic.thumbs')}>
	{#each pages as page (page.index)}
		<li>
			<button
				class={['thumb', { 'hidden-page': page.hidden }]}
				data-page={page.index}
				aria-label={t('web.comic.goTo', { page: page.index + 1 })}
				aria-current={current.includes(page.index) ? 'true' : undefined}
				title={page.hidden ? t('common.hiddenPage') : undefined}
				onclick={() => onselect(page.index)}
			>
				<img
					src={pageUrl(itemId, page.index, THUMB_WIDTH)}
					alt=""
					loading="lazy"
					decoding="async"
					style:aspect-ratio={aspectRatioOf(page) ?? '2 / 3'}
				/>
				<span class="n">{page.index + 1}</span>
			</button>
		</li>
	{/each}
</ul>

<style>
	.thumbs {
		list-style: none;
		margin: 0;
		display: flex;
		gap: 0.5rem;
		overflow-x: auto;
		padding: 0.5rem clamp(0.6rem, 3vw, 1.25rem);
		background: color-mix(in srgb, var(--reader-bg) 92%, var(--reader-fg));
		border-top: 1px solid color-mix(in srgb, var(--reader-fg) 15%, transparent);
		scroll-snap-type: x proximity;
	}

	.thumb {
		flex: 0 0 auto;
		display: grid;
		gap: 0.15rem;
		justify-items: center;
		width: 4.5rem;
		padding: 0.2rem;
		border: 2px solid transparent;
		border-radius: 6px;
		background: transparent;
		color: inherit;
		cursor: pointer;
	}

	.thumb[aria-current='true'] {
		border-color: var(--reader-link);
	}

	.hidden-page img {
		opacity: 0.35;
	}

	img {
		display: block;
		width: 100%;
		height: auto;
		background: color-mix(in srgb, var(--reader-fg) 12%, transparent);
		border-radius: 3px;
	}

	.n {
		font-size: 0.7rem;
		font-variant-numeric: tabular-nums;
	}
</style>
