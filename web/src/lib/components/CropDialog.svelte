<script lang="ts">
	// "Save page" / "Save region": the page as an image with a crop frame, the whole page by
	// default. Drag on the page to draw a new frame, drag inside it to move it; the arrow keys move
	// it and Shift with the arrows resizes it.
	import { beforeNavigate } from '$app/navigation';
	import { onMount, untrack } from 'svelte';
	import { holdClippingDialog } from '../journal/dialogs';
	import type { ClippingRect } from '../api/journal';
	import { t } from '../i18n/index.svelte';
	import {
		WHOLE_PAGE,
		isWholePage,
		moveRect,
		pointIn,
		rectFromDrag,
		resizeRect,
		type Point
	} from '../journal/rect';
	import Modal from './Modal.svelte';

	interface Props {
		/** The image of the page (a URL or a data: URL). */
		src: string;
		/** "Page 3". */
		label: string;
		/** Start with a smaller frame ("Save region") or the whole page ("Save page"). */
		initial?: ClippingRect;
		busy?: boolean;
		/** Why the last save failed. */
		error?: string | null;
		onsave: (rect: ClippingRect, note: string) => void;
		onclose: () => void;
	}

	let {
		src,
		label,
		initial = WHOLE_PAGE,
		busy = false,
		error = null,
		onsave,
		onclose
	}: Props = $props();

	let rect = $state<ClippingRect>(untrack(() => initial));
	let note = $state('');
	/** Asking before a typed note is thrown away. */
	let confirming = $state(false);
	let field: HTMLElement | undefined = $state();
	const focus = (node: HTMLElement) => node.focus();

	// Nothing closes it while a save is on its way: the answer belongs to this dialog.
	beforeNavigate(({ cancel }) => {
		if (busy) cancel();
	});
	onMount(holdClippingDialog);

	function keepWriting() {
		confirming = false;
		field?.focus();
	}

	function mayClose(): boolean {
		if (busy) return false;
		if (note.trim() === '') return true;
		confirming = true;
		return false;
	}
	let frame: HTMLElement | undefined = $state();
	let drag: { start: Point; from: ClippingRect; move: boolean } | null = null;

	function at(event: PointerEvent): Point {
		return pointIn({ x: event.clientX, y: event.clientY }, frame!.getBoundingClientRect());
	}

	function down(event: PointerEvent) {
		if (!frame) return;
		event.preventDefault();
		frame.setPointerCapture(event.pointerId);
		const p = at(event);
		const inside =
			!isWholePage(rect) &&
			p.x >= rect.x &&
			p.x <= rect.x + rect.w &&
			p.y >= rect.y &&
			p.y <= rect.y + rect.h;
		drag = { start: p, from: rect, move: inside };
	}

	function move(event: PointerEvent) {
		if (!drag || !frame) return;
		const p = at(event);
		if (drag.move) rect = moveRect(drag.from, p.x - drag.start.x, p.y - drag.start.y);
		else rect = rectFromDrag(drag.start, p) ?? drag.from;
	}

	function keys(event: KeyboardEvent) {
		const step = 0.02;
		const by: Record<string, [number, number]> = {
			ArrowLeft: [-step, 0],
			ArrowRight: [step, 0],
			ArrowUp: [0, -step],
			ArrowDown: [0, step]
		};
		const d = by[event.key];
		if (!d) return;
		event.preventDefault();
		event.stopPropagation();
		rect = event.shiftKey ? resizeRect(rect, ...d) : moveRect(rect, ...d);
	}
</script>

<Modal title={t('web.clippings.cropTitle', { page: label })} {onclose} guard={mayClose} wide>
	<form
		onsubmit={(e) => {
			e.preventDefault();
			if (!busy) onsave(rect, note);
		}}
	>
		<p class="muted hint">{t('web.clippings.cropHint')}</p>
		<div class="stage">
			<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
			<div
				class="frame"
				bind:this={frame}
				onpointerdown={down}
				onpointermove={move}
				onpointerup={() => (drag = null)}
				onpointercancel={() => (drag = null)}
				onkeydown={keys}
				tabindex="0"
				role="application"
				aria-label={t('web.clippings.cropArea')}
			>
				<img {src} alt={label} draggable="false" />
				<div
					class="crop"
					data-testid="crop"
					style:left="{rect.x * 100}%"
					style:top="{rect.y * 100}%"
					style:width="{rect.w * 100}%"
					style:height="{rect.h * 100}%"
				></div>
			</div>
		</div>
		<label class="field">
			<span>{t('common.note')}</span>
			<input maxlength="4000" bind:this={field} bind:value={note} />
		</label>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		{#if confirming}
			<div class="row" role="group" aria-label={t('web.clippings.discardNote')}>
				<span>{t('web.clippings.discardNote')}</span>
				<button
					class="btn danger"
					type="button"
					aria-disabled={busy}
					onclick={() => !busy && onclose()}
				>
					{t('web.journal.discard')}
				</button>
				<button class="btn secondary" type="button" onclick={keepWriting} {@attach focus}>
					{t('web.journal.keepWriting')}
				</button>
			</div>
		{/if}
		<div class="row">
			<button class="btn" type="submit" aria-disabled={busy}>
				{isWholePage(rect) ? t('web.clippings.savePage') : t('web.clippings.saveRegion')}
			</button>
			{#if !isWholePage(rect)}
				<button class="btn secondary" type="button" onclick={() => (rect = WHOLE_PAGE)}>
					{t('web.clippings.wholePage')}
				</button>
			{/if}
			<button
				class="btn secondary"
				type="button"
				aria-disabled={busy}
				onclick={() => mayClose() && onclose()}
			>
				{t('common.cancel')}
			</button>
		</div>
	</form>
</Modal>

<style>
	/* Not `disabled`: the button keeps the focus, so keys stay in the dialog. */
	button[aria-disabled='true'] {
		opacity: 0.6;
		cursor: progress;
	}

	form {
		display: grid;
		gap: 0.75rem;
	}

	.hint {
		margin: 0;
		font-size: var(--text-sm);
	}

	.stage {
		display: flex;
		justify-content: center;
	}

	.frame {
		position: relative;
		display: inline-block;
		line-height: 0;
		overflow: hidden;
		touch-action: none;
		user-select: none;
		cursor: crosshair;
	}

	img {
		max-width: 100%;
		max-height: 55vh;
		height: auto;
		width: auto;
	}

	.crop {
		position: absolute;
		border: 2px solid var(--focus);
		/* What is left out is dimmed. */
		box-shadow: 0 0 0 100vmax rgb(var(--shadow-color) / 0.55);
		cursor: move;
	}
</style>
