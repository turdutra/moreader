<script lang="ts">
	// A page or region clipping as a picture: the page image with only the rectangle showing.
	import { pageUrl } from '../../api/comics';
	import type { ClippingInfo } from '../../api/journal';
	import { t } from '../../i18n/index.svelte';
	import { pdfPageImage } from '../../journal/pdfPage';
	import { WHOLE_PAGE, cropStyle } from '../../journal/rect';

	let { clipping, label }: { clipping: ClippingInfo; label: string } = $props();

	let host: HTMLElement | undefined = $state();
	let src = $state<string | null>(null);
	let size = $state<{ width: number; height: number } | null>(null);
	let failed = $state(false);

	const rect = $derived(clipping.rect ?? WHOLE_PAGE);
	const crop = $derived(size ? cropStyle(rect, size.width, size.height) : null);
	const drawable = $derived(
		typeof clipping.item_id === 'number' &&
			typeof clipping.page_index === 'number' &&
			(clipping.item_kind === 'comic' || clipping.item_kind === 'pdf')
	);

	// Loaded when it comes near the screen.
	$effect(() => {
		const element = host;
		const item = clipping.item_id;
		const page = clipping.page_index;
		if (!element || !drawable || typeof item !== 'number' || typeof page !== 'number') return;
		const kind = clipping.item_kind;
		let current = true;
		const show = () => {
			if (kind === 'comic') src = pageUrl(item, page, 900);
			else
				pdfPageImage(item, page).then(
					(url) => {
						if (current) src = url;
					},
					() => (failed = true)
				);
		};
		if (typeof IntersectionObserver === 'undefined') show();
		else {
			const observer = new IntersectionObserver(
				(entries) => {
					if (!entries.some((e) => e.isIntersecting)) return;
					observer.disconnect();
					show();
				},
				{ rootMargin: '300px' }
			);
			observer.observe(element);
			return () => {
				current = false;
				observer.disconnect();
			};
		}
		return () => {
			current = false;
		};
	});
</script>

<span class="crop" bind:this={host} style:aspect-ratio={crop ? crop.aspect : 3 / 4}>
	{#if src && !failed}
		<img
			{src}
			alt={label}
			class={{ ready: crop !== null }}
			style:width={crop ? `${crop.width}%` : null}
			style:left={crop ? `${crop.left}%` : null}
			style:top={crop ? `${crop.top}%` : null}
			onload={(e) => {
				const img = e.currentTarget as HTMLImageElement;
				size = { width: img.naturalWidth, height: img.naturalHeight };
			}}
			onerror={() => (failed = true)}
		/>
	{:else if failed || !drawable}
		<span class="muted none">{t('web.clippings.noImage')}</span>
	{/if}
</span>

<style>
	.crop {
		display: block;
		position: relative;
		width: 100%;
		max-height: 30rem;
		overflow: hidden;
		border-radius: var(--radius-sm);
		background: var(--accent-soft);
	}

	img {
		position: absolute;
		max-width: none;
		opacity: 0;
	}

	img.ready {
		opacity: 1;
	}

	.none {
		display: grid;
		place-items: center;
		height: 100%;
		padding: 0.5rem;
		text-align: center;
		font-size: var(--text-sm);
	}
</style>
