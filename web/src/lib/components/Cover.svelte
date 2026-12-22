<script lang="ts">
	import { t } from '../i18n/index.svelte';
	import { coverUrl } from '../api/works';
	import { hueFromText } from '../format';

	interface Props {
		workId?: number;
		/** The picture's own address, for a book that is no work of the library. */
		src?: string | null;
		title: string;
		/** Names shown on the placeholder. */
		by?: string;
		hasCover: boolean;
		size?: 'thumb' | 'full';
		eager?: boolean;
		/** Changes when the cover does (e.g. the work's `updated_at`): refetches the image. */
		version?: number;
	}

	let {
		workId,
		src,
		title,
		by = '',
		hasCover,
		size = 'thumb',
		eager = false,
		version
	}: Props = $props();

	let failed = $state(false);
	const showImage = $derived(hasCover && !failed);
	const hue = $derived(hueFromText(title));
</script>

<div
	class="cover"
	data-testid="cover"
	style:--hue={hue}
	role={showImage ? undefined : 'img'}
	aria-label={showImage ? undefined : by ? t('common.byline', { title, author: by }) : title}
>
	{#if showImage}
		<img
			src={src ?? coverUrl(workId!, size, version)}
			alt=""
			loading={eager ? 'eager' : 'lazy'}
			decoding="async"
			onerror={() => (failed = true)}
		/>
	{:else}
		<span class="placeholder" aria-hidden="true">
			<span class="t">{title}</span>
			{#if by}<span class="a">{by}</span>{/if}
		</span>
	{/if}
</div>

<style>
	.cover {
		aspect-ratio: 2 / 3;
		width: 100%;
		border-radius: 6px;
		overflow: hidden;
		/* The lightness and saturation come from the theme tokens (styles/tokens.css). */
		background: hsl(var(--hue) var(--cover-bg-s) var(--cover-bg-l));
		color: hsl(var(--hue) var(--cover-fg-s) var(--cover-fg-l));
		box-shadow: var(--shadow-sm);
	}

	img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.placeholder {
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 0.5rem;
		height: 100%;
		padding: 0.75rem;
		text-align: center;
		overflow: hidden;
		border: 1px solid hsl(var(--hue) 30% 60% / 0.4);
		border-radius: 6px;
	}

	.t {
		font-family: var(--font-heading);
		font-weight: 400;
		line-height: 1.2;
		font-size: clamp(0.8rem, 1.1vw + 0.5rem, 1.15rem);
		display: -webkit-box;
		-webkit-line-clamp: 5;
		line-clamp: 5;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.a {
		font-size: 0.75rem;
		opacity: 0.8;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
</style>
