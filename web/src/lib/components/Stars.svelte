<script lang="ts">
	import { ratingLabel, starPoints } from '../rating';

	interface Props {
		/** Rating in half stars, 0 to 10. */
		halfStars: number;
		/** Height of the row of stars (CSS length). */
		size?: string;
		/** Leave the stars out of the accessibility tree (when a label is next to them). */
		decorative?: boolean;
	}

	let { halfStars, size = '1.1em', decorative = false }: Props = $props();

	const clip = $props.id();
	const star = (i: number) => starPoints(10 + i * 20, 10, 9, 3.8);
	const filled = $derived(Math.min(10, Math.max(0, halfStars)) * 10);
</script>

<svg
	class="stars"
	viewBox="0 0 100 20"
	style:height={size}
	style:width="calc({size} * 5)"
	role={decorative ? undefined : 'img'}
	aria-label={decorative ? undefined : ratingLabel(halfStars)}
	aria-hidden={decorative ? 'true' : undefined}
	focusable="false"
>
	<defs>
		<clipPath id="stars-{clip}"><rect x="0" y="0" width={filled} height="20" /></clipPath>
	</defs>
	{#each [0, 1, 2, 3, 4] as i (i)}
		<polygon class="empty" points={star(i)} />
	{/each}
	<g clip-path="url(#stars-{clip})">
		{#each [0, 1, 2, 3, 4] as i (i)}
			<polygon class="full" points={star(i)} />
		{/each}
	</g>
</svg>

<style>
	.stars {
		display: inline-block;
		vertical-align: middle;
	}

	.empty {
		fill: none;
		stroke: var(--star);
		stroke-width: 1.4;
		stroke-linejoin: round;
		opacity: 0.55;
	}

	.full {
		fill: var(--star);
		stroke: var(--star);
		stroke-width: 1.4;
		stroke-linejoin: round;
	}
</style>
