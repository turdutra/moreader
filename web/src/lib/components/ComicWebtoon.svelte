<script lang="ts">
	// Continuous vertical scroll (webtoon mode of the comic reader). Images load lazily; the page
	// "in view" (lib/reader/comic.ts `visiblePage`) is reported to the reader, which saves it.
	import { onMount, untrack, type Snippet } from 'svelte';
	import { pageUrl, type ComicPage } from '../api/comics';
	import { t } from '../i18n/index.svelte';
	import type { ClippingRect } from '../api/journal';
	import { longPress } from '../journal/longPress';
	import { aspectRatioOf, requestWidth, visiblePage } from '../reader/comic';

	interface Props {
		itemId: number;
		pages: ComicPage[];
		/** The page (0-based) to open on; read once, when the view is created. */
		startIndex: number;
		/** The page in view changed. */
		onpage: (index: number) => void;
		/** The reader did something themselves (scrolled, pressed a key): positions count now. */
		onuser: () => void;
		/** The user scrolled to another page (not layout, rotation or a jump). */
		onturn?: () => void;
		/** A finger held on a page. */
		onhold?: (index: number) => void;
		/** The region of an opened clipping. */
		region?: { page: number; rect: ClippingRect } | null;
		/** A tap in the middle toggles the bars. */
		ontoggle: () => void;
		reducedMotion?: boolean;
		/** What follows the last page (the "next chapter" card). */
		end?: Snippet;
	}

	let {
		itemId,
		pages,
		startIndex,
		onpage,
		onuser,
		onturn,
		ontoggle,
		onhold,
		region = null,
		reducedMotion = false,
		end
	}: Props = $props();

	/** The page the view opened on: read once, the prop follows the scroll afterwards. */
	const start = untrack(() => startIndex);

	/** The widest a strip is shown (CSS px): webtoons are made for a phone-width column. */
	const MAX_WIDTH = 900;

	let scroller: HTMLElement | undefined = $state();
	let viewW = $state(0);
	let viewH = $state(0);
	let loaded = $state<Record<number, true>>({});
	let failed = $state<Record<number, true>>({});
	let retryTick = $state(0);
	let restoring = true;
	let frame = 0;
	/** When the user last scrolled by hand, and the page in view then. */
	let scrolledAt = -Infinity;
	let inView = untrack(() => startIndex);
	/** A flung strip keeps moving after the finger is gone. */
	const SCROLL_MS = 3000;

	const dpr = $derived(typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1);
	const width = $derived(
		requestWidth({
			fit: 'width',
			viewportWidth: Math.max(viewW, 320),
			viewportHeight: viewH,
			dpr,
			across: 1,
			zoom: 1,
			maxCssWidth: MAX_WIDTH
		})
	);

	function items(): HTMLElement[] {
		return scroller ? Array.from(scroller.querySelectorAll<HTMLElement>('li[data-page]')) : [];
	}

	function report() {
		frame = 0;
		if (!scroller) return;
		if (restoring) return onpage(start); // still settling on the opened page
		const list = items();
		const tops = list.map((li) => li.offsetTop);
		const heights = list.map((li) => li.offsetHeight);
		const index = visiblePage(tops, heights, scroller.scrollTop, scroller.clientHeight);
		if (index !== inView && Date.now() - scrolledAt < SCROLL_MS) onturn?.();
		inView = index;
		onpage(index);
	}

	function onScroll() {
		if (frame === 0) frame = requestAnimationFrame(report);
	}

	function stopRestoring() {
		restoring = false;
	}

	function userInput() {
		stopRestoring();
		onuser();
	}

	/** Wheel, finger, keys or the scrollbar: a scroll that follows is the user's own. */
	function userScroll() {
		scrolledAt = Date.now();
		userInput();
	}

	function onPointerDown(event: PointerEvent) {
		// A press on the scroller itself is on its scrollbar (the strip is inside it).
		if (event.target === scroller) userScroll();
		else userInput();
	}

	function onKey(event: KeyboardEvent) {
		if (/^(Arrow|Page| |Home|End)/.test(event.key)) userScroll();
		else userInput();
	}

	function jump(index: number, smooth = false) {
		const li = items()[Math.min(Math.max(0, index), pages.length - 1)];
		if (!li || !scroller) return;
		scroller.scrollTo({
			top: li.offsetTop,
			behavior: smooth && !reducedMotion ? 'smooth' : 'instant'
		});
	}

	/** Scroll so that page `index` is at the top. */
	export function scrollToPage(index: number, smooth = false) {
		stopRestoring();
		scrolledAt = -Infinity;
		jump(index, smooth);
	}

	/** Scroll by most of a viewport (tap zones): `1` forward, `-1` back. */
	export function scrollScreen(direction: 1 | -1) {
		scrolledAt = Date.now();
		scroller?.scrollBy({
			top: direction * (scroller.clientHeight * 0.85),
			behavior: reducedMotion ? 'instant' : 'smooth'
		});
	}

	function onImageLoad(index: number) {
		loaded[index] = true;
		// Pages above the one we opened on change size as they load: keep the opened page in place.
		if (restoring && index <= start) jump(start);
	}

	function onClick(event: MouseEvent) {
		if ((event.target as HTMLElement).closest('a, button')) return;
		if (!scroller) return;
		const rect = scroller.getBoundingClientRect();
		const f = (event.clientX - rect.left) / Math.max(1, rect.width);
		if (f < 0.25) scrollScreen(-1);
		else if (f > 0.75) scrollScreen(1);
		else ontoggle();
	}

	onMount(() => {
		jump(start);
		report();
		// The arrow, Space and Page keys scroll the focused scroller.
		scroller?.focus({ preventScroll: true });
		const timer = setTimeout(stopRestoring, 2500);
		return () => {
			clearTimeout(timer);
			if (frame !== 0) cancelAnimationFrame(frame);
		};
	});
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
	class="webtoon"
	bind:this={scroller}
	bind:clientWidth={viewW}
	bind:clientHeight={viewH}
	onscroll={onScroll}
	onwheel={userScroll}
	ontouchstart={userInput}
	ontouchmove={userScroll}
	onpointerdown={onPointerDown}
	onkeydown={onKey}
	onclick={onClick}
	role="region"
	aria-label={t('web.comic.webtoonLabel')}
	tabindex="-1"
	data-testid="comic-webtoon"
>
	{#key retryTick}
		<ol class="strip">
			{#each pages as page, i (page.index)}
				<li
					data-page={i}
					class={{ pending: !loaded[i] && aspectRatioOf(page) === null }}
					style:aspect-ratio={loaded[i] ? null : aspectRatioOf(page)}
				>
					{#if failed[i]}
						<p class="fail" role="alert">
							{t('web.comic.notLoaded', { page: page.index + 1 })}
							<button
								class="btn small"
								onclick={() => {
									delete failed[i];
									retryTick += 1;
								}}
							>
								{t('common.retry')}
							</button>
						</p>
					{:else}
						<img
							{@attach longPress({ onhold: () => onhold?.(i) })}
							src={pageUrl(itemId, page.index, width)}
							alt={t('common.pageN', { page: page.index + 1 })}
							loading={Math.abs(i - start) <= 1 ? 'eager' : 'lazy'}
							decoding="async"
							onload={() => onImageLoad(i)}
							onerror={() => (failed[i] = true)}
						/>
						{#if page.hidden}
							<span class="hidden-mark">{t('common.hiddenPage')}</span>
						{/if}
						{#if region?.page === i && loaded[i]}
							<div
								class="outline"
								data-testid="clip-region"
								style:left="{region.rect.x * 100}%"
								style:top="{region.rect.y * 100}%"
								style:width="{region.rect.w * 100}%"
								style:height="{region.rect.h * 100}%"
							></div>
						{/if}
					{/if}
				</li>
			{/each}
		</ol>
	{/key}
	{@render end?.()}
</div>

<style>
	.webtoon {
		position: absolute;
		inset: 0;
		overflow-y: auto;
		overflow-x: hidden;
		overscroll-behavior: contain;
		outline: none;
	}

	.strip {
		list-style: none;
		margin: 0 auto;
		padding: 0;
		max-width: 900px;
	}

	li {
		display: block;
		position: relative;
		line-height: 0;
	}

	.hidden-mark {
		position: absolute;
		top: 0.5rem;
		left: 0.5rem;
		line-height: 1.4;
		padding: 0.15rem 0.5rem;
		border-radius: 4px;
		background: var(--comic-bg);
		border: 1px solid var(--comic-link);
		font-size: 0.8rem;
	}

	.outline {
		position: absolute;
		pointer-events: none;
		border: 3px solid var(--comic-link);
		border-radius: 3px;
	}

	li.pending {
		min-height: 40vh;
	}

	img {
		display: block;
		width: 100%;
		height: auto;
	}

	.fail {
		line-height: 1.4;
		padding: 2rem 1rem;
		text-align: center;
		margin: 0;
	}
</style>
