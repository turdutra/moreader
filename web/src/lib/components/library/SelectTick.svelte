<script lang="ts">
	// The tick box on a cover (ADR 0028). It sits beside the link, not in it, so ticking never
	// opens the book. It shows on hover and focus of the card (the `selectable` class of the
	// parent), and always while something is selected or on a touch screen.
	interface Props {
		/** The accessible name: "Select Dune". */
		label: string;
		selected: boolean;
		always: boolean;
		onpick: (on: boolean, range: boolean) => void;
	}

	let { label, selected, always, onpick }: Props = $props();
</script>

<label class={['tick', { always: always || selected }]}>
	<input
		type="checkbox"
		checked={selected}
		onclick={(e) => {
			const box = e.currentTarget;
			onpick(box.checked, e.shiftKey);
			// A full selection does not take it: the box must not say it did.
			queueMicrotask(() => (box.checked = selected));
		}}
	/>
	<span class="visually-hidden">{label}</span>
</label>

<style>
	.tick {
		position: absolute;
		top: 0.3rem;
		left: 0.3rem;
		z-index: 2;
		display: grid;
		place-items: center;
		width: 1.9rem;
		height: 1.9rem;
		border-radius: var(--radius-sm);
		background: var(--surface-raised);
		border: 1px solid var(--border-strong);
		cursor: pointer;
		pointer-events: auto;
		opacity: 0;
	}

	.tick.always,
	.tick:focus-within,
	:global(.selectable:hover) .tick,
	:global(.selectable:focus-within) .tick {
		opacity: 1;
	}

	@media (hover: none) {
		.tick {
			opacity: 1;
		}
	}

	input {
		width: 1.1rem;
		height: 1.1rem;
		margin: 0;
	}
</style>
