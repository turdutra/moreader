<script lang="ts">
	// A dialog the page opens by rendering it (`{#if open}<Modal ...>`): the browser's own modal
	// <dialog>, so focus stays inside, Esc closes it and the page behind cannot be used.
	import { t } from '../i18n/index.svelte';
	import { onMount, type Snippet } from 'svelte';

	interface Props {
		title: string;
		onclose: () => void;
		children: Snippet;
		wide?: boolean;
		/** Fill the whole screen on a phone. */
		sheet?: boolean;
		/**
		 * May it close now (Escape, the backdrop, "Close")? Return false to keep it open and ask
		 * first, so that something typed is not lost.
		 */
		guard?: () => boolean;
		/** Keys pressed in it do not reach the page's shortcuts (turning pages, say). */
		ownKeys?: boolean;
	}

	let {
		title,
		onclose,
		children,
		wide = false,
		sheet = false,
		guard,
		ownKeys = false
	}: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	const titleId = `modal-${Math.random().toString(36).slice(2, 9)}`;

	onMount(() => {
		if (dialog && !dialog.open) {
			dialog.showModal();
			// Start in the form, not on the "Close" button the browser would pick first.
			(
				dialog.querySelector<HTMLElement>('[data-autofocus]') ??
				dialog.querySelector<HTMLElement>('form input, form select, form textarea')
			)?.focus();
		}
		return () => dialog?.close();
	});

	function request() {
		if (!guard || guard()) onclose();
	}

	// A click on the backdrop (the dialog itself, outside its box) closes it.
	function onBackdrop(event: MouseEvent) {
		if (event.target === dialog) request();
	}

	// A guarded dialog decides about Escape itself: the browser would just close it.
	function onkeydown(event: KeyboardEvent) {
		if (ownKeys) event.stopPropagation();
		if (!guard || event.key !== 'Escape') return;
		event.preventDefault();
		event.stopPropagation();
		request();
	}

	function onnativecancel(event: Event) {
		if (!guard) return;
		event.preventDefault();
		request();
	}

	/** The browser closed it all the same (a second Escape): open it again if it may not go. */
	function onnativeclose() {
		if (guard && dialog?.isConnected && !guard()) dialog.showModal();
		else onclose();
	}
</script>

<dialog
	bind:this={dialog}
	class={{ wide, sheet }}
	aria-labelledby={titleId}
	onclose={onnativeclose}
	oncancel={onnativecancel}
	{onkeydown}
	onclick={onBackdrop}
>
	<div class="box">
		<div class="head">
			<h2 id={titleId}>{title}</h2>
			<button class="btn secondary small" type="button" onclick={request}>
				{t('common.close')}
			</button>
		</div>
		{@render children()}
	</div>
</dialog>

<style>
	dialog {
		width: min(32rem, calc(100vw - 2rem));
		max-height: calc(100vh - 2rem);
		padding: 0;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--surface-raised);
		color: var(--text);
		box-shadow: var(--shadow-lg);
	}

	dialog.wide {
		width: min(48rem, calc(100vw - 2rem));
	}

	@media (max-width: 36rem) {
		dialog.sheet {
			width: 100vw;
			max-width: 100vw;
			height: 100vh;
			height: 100dvh;
			max-height: none;
			margin: 0;
			border: 0;
			border-radius: 0;
		}
	}

	dialog::backdrop {
		background: color-mix(in srgb, var(--text) 50%, transparent);
	}

	.box {
		display: grid;
		gap: 0.9rem;
		padding: 1rem 1.25rem 1.25rem;
	}

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
	}

	h2 {
		margin: 0;
		font-size: var(--text-lg);
	}
</style>
