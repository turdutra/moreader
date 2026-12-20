<script lang="ts">
	import { ratingAfterKey, ratingFromPointer, ratingLabel, starsText } from '../rating';
	import Stars from './Stars.svelte';

	interface Props {
		/** The rating in half stars (0 = none). */
		value: number;
		/** Called with the new rating (0 clears it). */
		onchange: (halfStars: number) => void;
		disabled?: boolean;
		/** Accessible name, e.g. the book title. */
		label?: string;
	}

	let { value, onchange, disabled = false, label = 'Your rating' }: Props = $props();

	let hover = $state<number | null>(null);
	let row: HTMLElement | undefined = $state();

	const shown = $derived(hover ?? value);

	function pointerRating(event: PointerEvent | MouseEvent): number {
		if (!row) return 0;
		const box = row.getBoundingClientRect();
		return ratingFromPointer(event.clientX - box.left, box.width);
	}

	function onkeydown(event: KeyboardEvent) {
		if (disabled) return;
		const next = ratingAfterKey(value, event.key);
		if (next === null) return;
		event.preventDefault();
		if (next !== value) onchange(next);
	}

	function onclick(event: MouseEvent) {
		if (disabled) return;
		const picked = pointerRating(event);
		// Clicking the rating you already have clears it.
		onchange(picked === value ? 0 : picked);
	}
</script>

<div class="rating">
	<!-- A slider: arrow keys change it by half a star, Home/End/Delete clear or max it. -->
	<div
		bind:this={row}
		class={['slider', disabled && 'disabled']}
		role="slider"
		tabindex={disabled ? -1 : 0}
		aria-label={label}
		aria-valuemin="0"
		aria-valuemax="10"
		aria-valuenow={value}
		aria-valuetext={value === 0 ? 'Not rated' : `${starsText(value)} out of 5 stars`}
		aria-disabled={disabled}
		{onkeydown}
		{onclick}
		onpointermove={(e) => {
			if (!disabled && e.pointerType === 'mouse') hover = pointerRating(e);
		}}
		onpointerleave={() => (hover = null)}
	>
		<Stars halfStars={shown} size="1.6rem" decorative />
	</div>
	<span class="text muted" aria-hidden="true">
		{shown === 0 ? 'Not rated' : `${starsText(shown)} / 5`}
	</span>
	{#if value > 0}
		<button class="btn secondary small" type="button" {disabled} onclick={() => onchange(0)}>
			Clear<span class="visually-hidden"> rating ({ratingLabel(value)})</span>
		</button>
	{/if}
</div>

<style>
	.rating {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 0.75rem;
	}

	.slider {
		display: inline-block;
		line-height: 0;
		padding: 0.15rem 0.25rem;
		border-radius: 8px;
		cursor: pointer;
		touch-action: manipulation;
	}

	.slider.disabled {
		cursor: default;
		opacity: 0.6;
	}

	.text {
		min-width: 5rem;
		font-variant-numeric: tabular-nums;
	}
</style>
