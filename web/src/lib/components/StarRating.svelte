<script lang="ts">
	// Five hollow stars to rate with, half stars included. A click picks a rating at once. On the
	// keyboard the arrows only move the choice, and Enter or Space takes it: an arrow press must
	// not save (and open the review dialog) each time.
	import { t } from '../i18n/index.svelte';
	import { ratingAfterKey, ratingFromPointer, starsText } from '../rating';
	import Stars from './Stars.svelte';

	interface Props {
		/** The rating in half stars (0 = none). */
		value: number;
		/** Called with the chosen half stars, also when it is the rating you already have. */
		onpick: (halfStars: number) => void;
		disabled?: boolean;
		/** Accessible name, e.g. the book title. */
		label?: string;
	}

	let { value, onpick, disabled = false, label }: Props = $props();

	let hover = $state<number | null>(null);
	/** The choice made with the arrows, not yet taken. */
	let pending = $state<number | null>(null);
	let row: HTMLElement | undefined = $state();

	const hint = $props.id();
	const shown = $derived(hover ?? pending ?? value);

	function pointerRating(event: PointerEvent | MouseEvent): number {
		if (!row) return 0;
		const box = row.getBoundingClientRect();
		return ratingFromPointer(event.clientX - box.left, box.width);
	}

	function take(halfStars: number) {
		pending = null;
		hover = null;
		onpick(halfStars);
	}

	function onkeydown(event: KeyboardEvent) {
		if (disabled) return;
		if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			take(pending ?? value);
			return;
		}
		if (event.key === 'Escape') {
			pending = null;
			return;
		}
		if (event.key === 'Delete' || event.key === 'Backspace') {
			event.preventDefault();
			take(0);
			return;
		}
		const next = ratingAfterKey(pending ?? value, event.key);
		if (next === null) return;
		event.preventDefault();
		pending = next === value ? null : next;
	}

	function onclick(event: MouseEvent) {
		if (!disabled) take(pointerRating(event));
	}
</script>

<div class="rating">
	<div
		bind:this={row}
		class={['slider', disabled && 'disabled']}
		role="slider"
		tabindex={disabled ? -1 : 0}
		aria-label={label ?? t('common.yourRatingPlain')}
		aria-valuemin="0"
		aria-valuemax="10"
		aria-valuenow={pending ?? value}
		aria-valuetext={(pending ?? value) === 0
			? t('common.notRated')
			: t('common.starsOfFive', { stars: starsText(pending ?? value) })}
		aria-describedby={hint}
		aria-disabled={disabled}
		{onkeydown}
		{onclick}
		onblur={() => (pending = null)}
		onpointermove={(e) => {
			if (!disabled && e.pointerType === 'mouse') hover = pointerRating(e);
		}}
		onpointerleave={() => (hover = null)}
	>
		<Stars halfStars={shown} size="1.6rem" decorative />
	</div>
	<span id={hint} class="visually-hidden">{t('common.starKeys')}</span>
	{#if pending !== null}
		<span class="hint muted" aria-hidden="true">{starsText(pending)} {t('web.stars.keys')}</span>
	{/if}
</div>

<style>
	.rating {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
	}

	.slider {
		display: inline-block;
		line-height: 0;
		padding: 0.35rem 0.25rem;
		border-radius: var(--radius-sm);
		cursor: pointer;
		touch-action: manipulation;
	}

	.slider.disabled {
		cursor: default;
		opacity: 0.6;
	}

	.hint {
		font-size: var(--text-sm);
		font-variant-numeric: tabular-nums;
	}
</style>
