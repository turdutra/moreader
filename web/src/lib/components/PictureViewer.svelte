<script lang="ts">
	// A picture of the book, large, over the page (ADR 0039 slice 7): pinch, wheel or double tap to
	// zoom, drag to move; Esc, the button or a tap closes. A modal <dialog> keeps the focus in.
	import { onMount } from 'svelte';
	import { t } from '../i18n/index.svelte';
	import { FIT, clampView, zoomAt, type View } from '../reader/zoom';

	interface Props {
		src: string;
		alt: string;
		onclose: () => void;
	}

	let { src, alt, onclose }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let stage: HTMLElement | undefined = $state();
	let img: HTMLImageElement | undefined = $state();
	let view = $state<View>(FIT);

	/** A second tap within this many ms is a double tap; a single one closes after it. */
	const DOUBLE_MS = 300;
	// Read by the handlers only, never shown.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	const pointers = new Map<number, { x: number; y: number }>();
	let moved = false;
	let lastTap = 0;
	let closing: ReturnType<typeof setTimeout> | undefined;

	onMount(() => {
		if (typeof dialog?.showModal === 'function') dialog.showModal();
		else dialog?.setAttribute('open', '');
		return () => clearTimeout(closing);
	});

	const sizes = () =>
		[
			{ width: stage?.clientWidth ?? 0, height: stage?.clientHeight ?? 0 },
			{ width: img?.offsetWidth ?? 0, height: img?.offsetHeight ?? 0 }
		] as const;

	/** A point of the screen, from the middle of the stage. */
	function fromMiddle(x: number, y: number) {
		const r = stage?.getBoundingClientRect();
		return r ? ([x - r.left - r.width / 2, y - r.top - r.height / 2] as const) : ([0, 0] as const);
	}

	function zoom(factor: number, x = 0, y = 0) {
		view = zoomAt(view, factor, x, y, ...sizes());
	}

	const pan = (dx: number, dy: number) => {
		view = clampView({ ...view, x: view.x + dx, y: view.y + dy }, ...sizes());
	};

	function onWheel(event: WheelEvent) {
		event.preventDefault();
		zoom(Math.exp(-event.deltaY / 300), ...fromMiddle(event.clientX, event.clientY));
	}

	function onPointerDown(event: PointerEvent) {
		if (pointers.size === 0) moved = false;
		pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
		stage?.setPointerCapture?.(event.pointerId);
	}

	function spread(): { distance: number; x: number; y: number } {
		const [a, b] = [...pointers.values()];
		return { distance: Math.hypot(a.x - b.x, a.y - b.y), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
	}

	function onPointerMove(event: PointerEvent) {
		const last = pointers.get(event.pointerId);
		if (!last) return;
		const dx = event.clientX - last.x;
		const dy = event.clientY - last.y;
		if (Math.abs(dx) + Math.abs(dy) > 3) moved = true;
		else if (!moved) return;
		if (pointers.size === 1) {
			pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
			pan(dx, dy);
		} else if (pointers.size === 2) {
			const before = spread();
			pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
			const after = spread();
			pan(after.x - before.x, after.y - before.y);
			if (before.distance > 0)
				zoom(after.distance / before.distance, ...fromMiddle(after.x, after.y));
		}
	}

	function onPointerUp(event: PointerEvent) {
		if (!pointers.delete(event.pointerId) || pointers.size > 0 || moved) return;
		const now = Date.now();
		if (now - lastTap < DOUBLE_MS) {
			clearTimeout(closing);
			lastTap = 0;
			if (view.scale > 1) view = FIT;
			else zoom(2.5, ...fromMiddle(event.clientX, event.clientY));
		} else {
			lastTap = now;
			if (view.scale === 1) closing = setTimeout(onclose, DOUBLE_MS);
		}
	}

	function onKeydown(event: KeyboardEvent) {
		const step = 60;
		const keys: Record<string, () => void> = {
			'+': () => zoom(1.5),
			'=': () => zoom(1.5),
			'-': () => zoom(1 / 1.5),
			'0': () => (view = FIT),
			ArrowLeft: () => pan(step, 0),
			ArrowRight: () => pan(-step, 0),
			ArrowUp: () => pan(0, step),
			ArrowDown: () => pan(0, -step),
			Escape: onclose
		};
		const act = keys[event.key];
		// The reader behind must not turn pages.
		event.stopPropagation();
		if (!act) return;
		event.preventDefault();
		act();
	}
</script>

<dialog
	bind:this={dialog}
	aria-label={alt || t('reader.picture')}
	data-testid="picture-viewer"
	oncancel={(e) => {
		e.preventDefault();
		onclose();
	}}
	onkeydown={onKeydown}
>
	<!-- The picture is moved with pointers; the keyboard has + - 0, the arrows and Esc. -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="stage"
		bind:this={stage}
		onwheel={onWheel}
		onpointerdown={onPointerDown}
		onpointermove={onPointerMove}
		onpointerup={onPointerUp}
		onpointercancel={(e) => pointers.delete(e.pointerId)}
	>
		<img
			bind:this={img}
			{src}
			alt={alt || t('reader.pictureNoText')}
			draggable="false"
			style:transform={`translate(${view.x}px, ${view.y}px) scale(${view.scale})`}
		/>
	</div>
	{#if alt}<p class="alt">{alt}</p>{/if}
	<div class="tools">
		<button
			class="btn small"
			type="button"
			aria-label={t('web.reader.zoomOut')}
			onclick={() => zoom(1 / 1.5)}
		>
			−
		</button>
		<button
			class="btn small"
			type="button"
			aria-label={t('web.reader.zoomIn')}
			onclick={() => zoom(1.5)}
		>
			+
		</button>
		<!-- svelte-ignore a11y_autofocus -->
		<button class="btn small" type="button" autofocus onclick={onclose}>{t('common.close')}</button>
	</div>
</dialog>

<style>
	dialog {
		position: fixed;
		inset: 0;
		width: 100%;
		height: 100%;
		max-width: none;
		max-height: none;
		margin: 0;
		padding: 0;
		border: 0;
		/* The reader's colours: a drawing without a background looks as it does on the page. */
		background: var(--reader-bg, var(--bg));
		color: var(--reader-fg, var(--text));
		display: flex;
		flex-direction: column;
	}

	.stage {
		flex: 1;
		min-height: 0;
		display: grid;
		place-items: center;
		overflow: hidden;
		touch-action: none;
		cursor: grab;
	}

	img {
		max-width: 100vw;
		max-height: 80vh;
		object-fit: contain;
		user-select: none;
	}

	.alt {
		margin: 0;
		padding: 0.4rem 1rem;
		max-height: 6rem;
		overflow: auto;
		text-align: center;
		font-size: var(--text-sm);
	}

	.tools {
		display: flex;
		gap: 0.5rem;
		justify-content: center;
		padding: 0.5rem 0.5rem calc(0.5rem + env(safe-area-inset-bottom, 0px));
	}
</style>
