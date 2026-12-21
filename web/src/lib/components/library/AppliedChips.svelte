<script lang="ts">
	// The chips carried into a series or folder page: what narrows it, each removable. A smart
	// folder's own rules are shown apart, locked.
	import { resolve } from '$app/paths';
	import { t } from '../../i18n/index.svelte';
	import { describeCondition, kindName, parseFilterText } from '../../organise/filter';

	interface Props {
		kind: string | null;
		filter: string | null;
		/** The page without them. */
		clearHref: string;
	}

	let { kind, filter, clearHref }: Props = $props();

	const parts = $derived.by(() => {
		const out: string[] = [];
		if (kind) out.push(kind === 'ebook' ? t('common.ebooks') : kindName(kind));
		const model = filter ? parseFilterText(filter).model : null;
		if (model) out.push(...model.conditions.map((c) => describeCondition(c, {})));
		else if (filter) out.push(t('web.library.customFilter'));
		return out;
	});
</script>

{#if parts.length > 0}
	<p class="applied" data-testid="applied-chips">
		{#each parts as part, i (i)}<span class="chip">{part}</span>{/each}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
		<a href={clearHref || resolve('/')}>{t('common.clearFilter')}</a>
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
