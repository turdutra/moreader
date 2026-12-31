<script lang="ts">
	// The footnote or endnote behind a link, next to it: reading it does not leave the page.
	import { t } from '../i18n/index.svelte';
	import { placePopover, type Box } from '../reader/popover';

	interface Props {
		text: string;
		/** The link, in the coordinates of the stage. */
		rect: Box;
		width: number;
		height: number;
		/** The book's language tag. */
		language?: string | null;
		/** Go to the note's own place (not offered when the page does not show it). */
		ongo?: () => void;
		onclose: () => void;
	}

	let { text, rect, width, height, language = null, ongo, onclose }: Props = $props();

	const POPUP_WIDTH = 384;
	const place = $derived(placePopover(rect, { width, height }, Math.min(POPUP_WIDTH, width - 16)));

	/** Read out, and scrolled with the keys; Escape closes it from here too. */
	function focus(node: HTMLElement) {
		node.focus({ preventScroll: true });
	}
</script>

<div
	class="popup"
	role="dialog"
	tabindex="-1"
	aria-label={t('reader.footnote')}
	data-testid="note-popup"
	style:left="{place.left}px"
	style:top={place.top === undefined ? 'auto' : `${place.top}px`}
	style:bottom={place.bottom === undefined ? 'auto' : `${place.bottom}px`}
	style:max-height="{place.maxHeight}px"
	{@attach focus}
>
	<div class="text" lang={language}>{text}</div>
	<div class="tools">
		{#if ongo}
			<button type="button" class="btn small secondary" onclick={ongo}>
				{t('reader.goToNote')}
			</button>
		{/if}
		<button type="button" class="btn small secondary" onclick={onclose}>
			{t('common.close')}
		</button>
	</div>
</div>

<style>
	.popup {
		position: absolute;
		z-index: 4;
		width: min(24rem, calc(100% - 1rem));
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: var(--space-3);
		background: var(--surface-raised);
		color: var(--text);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		box-shadow: var(--shadow-lg);
	}

	.popup:focus {
		outline: none;
	}

	/* The note scrolls, its buttons stay. */
	.text {
		flex: 0 1 auto;
		min-height: 0;
		overflow-y: auto;
		white-space: pre-line;
		overflow-wrap: anywhere;
	}

	.tools {
		flex: 0 0 auto;
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}

	/* On a phone it is a sheet at the bottom, like the popup of a selection. */
	@media (max-width: 36rem) {
		.popup {
			left: 0 !important;
			right: 0;
			top: auto !important;
			bottom: 0 !important;
			width: 100%;
			max-height: 50% !important;
			border-radius: var(--radius-lg) var(--radius-lg) 0 0;
		}
	}
</style>
