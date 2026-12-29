<script lang="ts">
	// One group of the Filter dialog: its name, the button that opens or folds it, and its choices.
	import type { Snippet } from 'svelte';
	import PencilIcon from '../PencilIcon.svelte';

	interface Props {
		title: string;
		/** Is the folded group open? Only meant with `toggle`. */
		open?: boolean;
		/** What the button that opens or folds the group says; left out when there is nothing to. */
		toggle?: string | null;
		ontoggle?: () => void;
		/** A pencil beside the name: change the choices themselves. */
		editLabel?: string;
		onedit?: () => void;
		children: Snippet;
	}

	let {
		title,
		open = false,
		toggle = null,
		ontoggle,
		editLabel,
		onedit,
		children
	}: Props = $props();

	const id = `group-${Math.random().toString(36).slice(2, 9)}`;
</script>

<div class="group" role="group" aria-labelledby="{id}-name">
	<div class="head">
		<h3 id="{id}-name">{title}</h3>
		{#if onedit}
			<button class="quiet" type="button" aria-label={editLabel} title={editLabel} onclick={onedit}>
				<PencilIcon />
			</button>
		{/if}
		{#if toggle}
			<button
				class="quiet more"
				type="button"
				aria-expanded={open}
				aria-controls="{id}-choices"
				aria-label="{toggle}: {title}"
				onclick={ontoggle}
			>
				{toggle}
				<span aria-hidden="true">{open ? '▴' : '▾'}</span>
			</button>
		{/if}
	</div>
	<div class="choices" id="{id}-choices">
		{@render children()}
	</div>
</div>

<style>
	.group {
		display: grid;
		gap: 0.5rem;
		padding-block: 0.7rem;
		border-bottom: 1px solid var(--border);
	}

	.head {
		display: flex;
		gap: 0.25rem;
		align-items: center;
	}

	h3 {
		margin: 0 auto 0 0;
		font-family: var(--font-ui);
		font-size: var(--text-base);
		font-weight: var(--weight-bold);
	}

	.quiet {
		display: inline-flex;
		gap: 0.3rem;
		align-items: center;
		padding: 0.2rem 0.4rem;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--muted);
		cursor: pointer;
	}

	.quiet:hover {
		background: var(--accent-soft);
	}

	.more {
		color: var(--accent);
		font-size: var(--text-sm);
		font-weight: var(--weight-bold);
	}

	.choices {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.choices:not(:has(*)) {
		display: none;
	}
</style>
