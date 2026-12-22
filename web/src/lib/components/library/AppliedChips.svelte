<script lang="ts">
	// The Library's filters carried into a series or folder page: what narrows it, with a way to
	// drop it. A smart folder's own rules are shown apart, locked.
	import { resolve } from '$app/paths';
	import { t } from '../../i18n/index.svelte';
	import { isEmpty, type LibraryFilters } from '../../library/filters';
	import { filterLabels } from '../../library/labels';

	interface Props {
		filters: LibraryFilters;
		/** The page without them. */
		clearHref: string;
		onclear: () => void;
	}

	let { filters, clearHref, onclear }: Props = $props();

	const parts = $derived(isEmpty(filters) ? [] : filterLabels(filters));
</script>

{#if parts.length > 0}
	<p class="applied" data-testid="applied-chips">
		{#each parts as part, i (i)}<span class="chip">{part}</span>{/each}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
		<a href={clearHref || resolve('/')} onclick={onclear}>{t('common.clearFilter')}</a>
	</p>
{/if}

<style>
	.applied {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
	}

	.chip {
		padding: 0.1rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-pill);
		background: var(--accent-soft);
		font-size: var(--text-sm);
	}
</style>
