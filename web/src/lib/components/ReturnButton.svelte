<script lang="ts">
	// The way back after a jump (returnPoint.svelte.ts): a small button in the reader's bottom bar
	// that says the place, or over the page, in words, while the bars are away.
	import { t } from '../i18n/index.svelte';

	interface Props {
		/** The place, short: "34%", "Page 12". */
		place: string;
		floating?: boolean;
		onclick: () => void;
	}

	let { place, floating = false, onclick }: Props = $props();
	const label = $derived(t('web.clippings.backToPlace'));
</script>

<button
	class={['btn', 'small', 'secondary', { floating }]}
	type="button"
	aria-label={label}
	title={label}
	data-testid="return-point"
	{onclick}
>
	<span aria-hidden="true">↩</span>
	{floating ? label : place}
</button>

<style>
	button {
		flex: 0 0 auto;
		white-space: nowrap;
	}

	.floating {
		display: block;
		width: max-content;
		max-width: calc(100% - 1rem);
		margin: 0 auto;
		background: var(--surface-raised);
		color: var(--text);
		box-shadow: var(--shadow-md);
		pointer-events: auto;
	}
</style>
