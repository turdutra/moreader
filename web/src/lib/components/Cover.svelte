<script lang="ts">
	import { coverUrl } from '../api/works';
	import { hueFromText } from '../format';

	interface Props {
		workId: number;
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
	aria-label={showImage ? undefined : `${title}${by ? ` by ${by}` : ''}`}
>
	{#if showImage}
		<img
			src={coverUrl(workId, size, version)}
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
		background: hsl(var(--hue) 35% 88%);
		color: hsl(var(--hue) 40% 22%);
		box-shadow: 0 1px 4px rgb(0 0 0 / 0.2);
	}

	@media (prefers-color-scheme: dark) {
		.cover {
			background: hsl(var(--hue) 25% 22%);
			color: hsl(var(--hue) 40% 88%);
		}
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
		font-family: Georgia, 'Times New Roman', serif;
		font-weight: 700;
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
