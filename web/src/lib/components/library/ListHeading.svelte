<script lang="ts">
	// The line above the books (ADR 0036): what is listed, and the Sort button.
	import type { Snippet } from 'svelte';
	import { t } from '../../i18n/index.svelte';

	interface Props {
		/** A search or a filter is on: "Results" instead of "All books". */
		filtering: boolean;
		/** The Sort button. */
		children: Snippet;
	}

	let { filtering, children }: Props = $props();
</script>

<div class="listhead" data-testid="list-heading">
	<h2>{filtering ? t('common.results') : t('common.allBooks')}</h2>
	{@render children()}
</div>

<style>
	.listhead {
		display: flex;
		gap: 0.75rem;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 0.5rem;
	}

	h2 {
		margin: 0;
		font-size: var(--text-lg);
	}
</style>
