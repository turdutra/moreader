<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import type { ProgressInfo } from '../api/progress';
	import { errorMessage } from '../format';
	import { pdfLocator, pdfPageOf, pdfPercent, parseLocator } from '../reader/locator';
	import { createPdfEngine, type PdfEngine } from '../reader/pdf';
	import { clampPage, nextZoom, parsePageInput, type FitMode } from '../reader/pdfMath';
	import { createProgressSaver, nowSeconds, type ProgressSaver } from '../reader/progressSaver';

	interface Props {
		itemId: number;
		fileUrl: string;
		title: string;
		backHref: string;
		initial: ProgressInfo | null;
	}

	let { itemId, fileUrl, title, backHref, initial }: Props = $props();

	let canvas: HTMLCanvasElement | undefined = $state();
	let scroller: HTMLElement | undefined = $state();
	let engine: PdfEngine | null = null;
	let saver: ProgressSaver | null = null;

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let failure = $state<string | null>(null);
	let pages = $state(0);
	let page = $state(1);
	let pageText = $state('1');
	let fit = $state<FitMode>('width');
	let zoom = $state(1);
	let scale = $state(1);
	let rendering = $state(false);
	let conflict = $state<ProgressInfo | null>(null);
	let tracking = false;
	let box = { width: 0, height: 0 };

	const percent = $derived(pages > 0 ? Math.round(pdfPercent(page, pages)) : 0);

	async function draw() {
		if (!engine || !canvas || pages === 0 || box.width === 0) return;
		rendering = true;
		try {
			const result = await engine.render(canvas, page, {
				fit,
				zoom,
				boxWidth: box.width,
				boxHeight: box.height
			});
			if (result) scale = result.scale;
			if (scroller) scroller.scrollTop = 0;
		} catch (e) {
			failure = errorMessage(e);
			phase = 'error';
		} finally {
			rendering = false;
		}
	}

	function goTo(next: number) {
		const clamped = clampPage(next, pages);
		pageText = String(clamped);
		if (clamped === page) return;
		page = clamped;
		tracking = true;
		void draw();
		savePosition();
	}

	function savePosition() {
		if (!tracking || pages === 0) return;
		saver?.save({
			locator: pdfLocator(page, pages),
			percent: pdfPercent(page, pages),
			updated_at: nowSeconds()
		});
	}

	function zoomBy(dir: 1 | -1) {
		zoom = nextZoom(scale, dir);
		fit = 'custom';
		void draw();
	}

	function setFit(mode: FitMode) {
		fit = mode;
		void draw();
	}

	function submitPage(event: Event) {
		event.preventDefault();
		const n = parsePageInput(pageText, pages);
		if (n === null) pageText = String(page);
		else goTo(n);
	}

	function onKeydown(event: KeyboardEvent) {
		const target = event.target as HTMLElement | null;
		if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return;
		switch (event.key) {
			case 'ArrowRight':
			case 'PageDown':
				event.preventDefault();
				goTo(page + 1);
				break;
			case 'ArrowLeft':
			case 'PageUp':
				event.preventDefault();
				goTo(page - 1);
				break;
			case 'Home':
				goTo(1);
				break;
			case 'End':
				goTo(pages);
				break;
			case '+':
			case '=':
				zoomBy(1);
				break;
			case '-':
				zoomBy(-1);
				break;
		}
	}

	// A horizontal swipe turns the page (only when the page is not wider than the screen).
	let swipe: { x: number; y: number } | null = null;
	function onPointerDown(event: PointerEvent) {
		swipe = event.pointerType === 'touch' ? { x: event.clientX, y: event.clientY } : null;
	}
	function onPointerUp(event: PointerEvent) {
		const start = swipe;
		swipe = null;
		if (!start || !scroller) return;
		const dx = event.clientX - start.x;
		const dy = event.clientY - start.y;
		const fitsWidth = scroller.scrollWidth <= scroller.clientWidth + 1;
		if (fitsWidth && Math.abs(dx) > 70 && Math.abs(dx) > Math.abs(dy) * 1.5) {
			goTo(page + (dx < 0 ? 1 : -1));
		}
	}

	function jumpToConflict() {
		const current = conflict;
		conflict = null;
		const n = current ? pdfPageOf(parseLocator(current.locator), pages) : null;
		if (n !== null) {
			tracking = false;
			goTo(n);
			setTimeout(() => (tracking = true), 400);
		}
	}

	onMount(() => {
		saver = createProgressSaver(itemId, { onStale: (current) => (conflict = current) });
		const instance = createPdfEngine();
		engine = instance;

		let resizeTimer: ReturnType<typeof setTimeout> | undefined;
		const observer = new ResizeObserver(([entry]) => {
			const { width, height } = entry.contentRect;
			const first = box.width === 0;
			box = { width, height };
			if (first) return;
			clearTimeout(resizeTimer);
			resizeTimer = setTimeout(() => void draw(), 150);
		});
		if (scroller) observer.observe(scroller);

		void (async () => {
			try {
				const info = await instance.open(fileUrl);
				pages = info.pages;
				const saved = initial ? pdfPageOf(parseLocator(initial.locator), pages) : null;
				page = saved ?? 1;
				pageText = String(page);
				phase = 'ready';
				// The canvas exists once the phase is ready.
				await new Promise((resolve) => requestAnimationFrame(resolve));
				if (box.width === 0 && scroller) {
					const r = scroller.getBoundingClientRect();
					box = { width: r.width, height: r.height };
				}
				await draw();
				setTimeout(() => (tracking = true), 400);
			} catch (e) {
				failure = errorMessage(e);
				phase = 'error';
			}
		})();

		return () => {
			observer.disconnect();
			clearTimeout(resizeTimer);
		};
	});

	onDestroy(() => {
		saver?.dispose();
		void engine?.destroy();
	});
</script>

<svelte:window onkeydown={onKeydown} />

<div class="reader" data-testid="pdf-reader">
	<header class="bar top">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
		<a class="back" href={backHref} aria-label="Back to the book">←</a>
		<h1 class="title">{title}</h1>

		<form class="pager" onsubmit={submitPage}>
			<button
				type="button"
				class="btn small secondary"
				aria-label="Previous page"
				disabled={page <= 1}
				onclick={() => goTo(page - 1)}
			>
				‹
			</button>
			<label class="visually-hidden" for="pdf-page">Page</label>
			<input
				id="pdf-page"
				class="page-input"
				inputmode="numeric"
				autocomplete="off"
				bind:value={pageText}
				onfocus={(e) => (e.currentTarget as HTMLInputElement).select()}
				disabled={phase !== 'ready'}
			/>
			<span class="of">/ {pages || '…'}</span>
			<button
				type="button"
				class="btn small secondary"
				aria-label="Next page"
				disabled={page >= pages}
				onclick={() => goTo(page + 1)}
			>
				›
			</button>
		</form>

		<div class="zoom">
			<button
				class="btn small secondary"
				aria-label="Zoom out"
				onclick={() => zoomBy(-1)}
				disabled={phase !== 'ready'}
			>
				−
			</button>
			<span class="zoom-label" aria-live="off">{Math.round(scale * 100)}%</span>
			<button
				class="btn small secondary"
				aria-label="Zoom in"
				onclick={() => zoomBy(1)}
				disabled={phase !== 'ready'}
			>
				+
			</button>
			<button
				class="btn small secondary"
				aria-pressed={fit === 'width'}
				onclick={() => setFit('width')}
				disabled={phase !== 'ready'}
			>
				Fit width
			</button>
			<button
				class="btn small secondary"
				aria-pressed={fit === 'page'}
				onclick={() => setFit('page')}
				disabled={phase !== 'ready'}
			>
				Fit page
			</button>
		</div>
	</header>

	<div
		class="scroller"
		bind:this={scroller}
		onpointerdown={onPointerDown}
		onpointerup={onPointerUp}
		role="document"
	>
		{#if phase === 'error'}
			<div class="center" role="alert">
				<p>{failure}</p>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
				<a class="btn" href={backHref}>Back to the book</a>
			</div>
		{:else if phase === 'loading'}
			<p class="center" role="status">Opening the PDF…</p>
		{:else}
			<canvas bind:this={canvas} class={{ busy: rendering }} aria-label={`Page ${page} of ${pages}`}
			></canvas>
		{/if}
	</div>

	{#if conflict}
		<div class="banner" role="status">
			Another device is further along (page {pdfPageOf(parseLocator(conflict.locator), pages) ??
				'?'}).
			<button class="btn small" onclick={jumpToConflict}>Jump there</button>
			<button class="btn small secondary" onclick={() => (conflict = null)}>Stay here</button>
		</div>
	{/if}

	<footer class="bar bottom">
		<input
			type="range"
			aria-label="Page"
			min="1"
			max={Math.max(1, pages)}
			step="1"
			value={page}
			disabled={phase !== 'ready'}
			onchange={(e) => goTo(Number((e.currentTarget as HTMLInputElement).value))}
		/>
		<span class="pct">{percent}%</span>
	</footer>
</div>

<style>
	.reader {
		position: fixed;
		inset: 0 0 var(--miniplayer-h, 0px) 0;
		z-index: 20;
		display: flex;
		flex-direction: column;
		background: var(--bg);
		color: var(--text);
	}

	.bar {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem 0.75rem;
		padding: 0.4rem clamp(0.6rem, 3vw, 1.25rem);
		background: var(--surface);
		flex: 0 0 auto;
	}

	.bar.top {
		padding-top: calc(0.4rem + env(safe-area-inset-top, 0px));
		border-bottom: 1px solid var(--border);
	}

	.bar.bottom {
		padding-bottom: calc(0.4rem + env(safe-area-inset-bottom, 0px));
		border-top: 1px solid var(--border);
	}

	.back {
		text-decoration: none;
		font-size: 1.4rem;
		line-height: 1;
		padding: 0.2rem 0.5rem;
	}

	.title {
		flex: 1 1 8rem;
		margin: 0;
		font-size: 1rem;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.pager,
	.zoom {
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}

	.page-input {
		width: 3.5rem;
		text-align: center;
		padding: 0.25rem;
	}

	.of,
	.zoom-label {
		font-variant-numeric: tabular-nums;
		color: var(--muted);
		font-size: 0.9rem;
	}

	.zoom-label {
		min-width: 3rem;
		text-align: center;
	}

	[aria-pressed='true'] {
		background: var(--accent);
		color: var(--accent-text);
	}

	.scroller {
		flex: 1 1 auto;
		min-height: 0;
		overflow: auto;
		display: grid;
		justify-content: safe center;
		align-content: safe center;
		padding: 0.75rem;
		background: color-mix(in srgb, var(--bg) 85%, var(--text));
		touch-action: pan-x pan-y pinch-zoom;
	}

	canvas {
		display: block;
		/* A PDF page is white paper in every theme. */
		background: #fff;
		box-shadow: 0 2px 12px rgb(var(--shadow-color) / 0.25);
	}

	canvas.busy {
		opacity: 0.85;
	}

	.center {
		display: grid;
		justify-items: center;
		gap: 0.75rem;
		margin: auto;
		padding: 1rem;
		text-align: center;
	}

	.banner {
		position: absolute;
		left: 50%;
		bottom: 3.5rem;
		transform: translateX(-50%);
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		justify-content: center;
		max-width: calc(100% - 2rem);
		padding: 0.5rem 0.9rem;
		border-radius: 10px;
		background: var(--surface);
		border: 1px solid var(--border);
		box-shadow: var(--shadow-lg);
	}

	.bottom input {
		flex: 1;
		min-width: 0;
		accent-color: var(--accent);
	}

	.pct {
		min-width: 3rem;
		text-align: right;
		font-variant-numeric: tabular-nums;
		font-size: 0.85rem;
	}
</style>
