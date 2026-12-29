<script lang="ts">
	// A choice as a pill: a tick box underneath, so that it is one for keyboards and screen readers.
	interface Props {
		label: string;
		checked: boolean;
		/** How many books have it, said after the name. */
		count?: number;
		onchange: (on: boolean) => void;
	}

	let { label, checked, count, onchange }: Props = $props();
</script>

<label class={['pill', { on: checked }]}>
	<input type="checkbox" {checked} onchange={(e) => onchange(e.currentTarget.checked)} />
	<span>{label}</span>
	{#if count !== undefined}<span class="count">{count}</span>{/if}
</label>

<style>
	.pill {
		position: relative;
		display: inline-flex;
		gap: 0.35rem;
		align-items: baseline;
		padding: 0.3rem 0.8rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
		cursor: pointer;
	}

	/* The box covers the pill, so that a click anywhere on it is a click on the box. */
	input {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		margin: 0;
		opacity: 0;
		cursor: pointer;
	}

	.pill.on {
		border-color: var(--accent);
		background: var(--accent);
		color: var(--accent-text);
		font-weight: var(--weight-bold);
	}

	.pill:has(input:focus-visible) {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}

	.count {
		font-size: var(--text-xs);
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
	}
</style>
