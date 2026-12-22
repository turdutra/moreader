<script lang="ts">
	// The year and the description of a series (ADR 0029). A long description shows three lines
	// until asked for.
	import type { SeriesDetail } from '../api/comics';
	import { t } from '../i18n/index.svelte';
	import { isLongDescription } from '../series';
	import SourceCredit from './SourceCredit.svelte';

	let { series }: { series: SeriesDetail } = $props();

	let expanded = $state(false);
	const long = $derived(isLongDescription(series.description ?? ''));
</script>

{#if series.published_year}<p class="muted year">{series.published_year}</p>{/if}
{#if series.description}
	<!-- Plain text only: never {@html}. Line breaks come from the CSS. -->
	<p id="series-description" class={['description', long && !expanded && 'folded']}>
		{series.description}
	</p>
	{#if long}
		<button
			class="link"
			type="button"
			aria-expanded={expanded}
			aria-controls="series-description"
			onclick={() => (expanded = !expanded)}
		>
			{expanded ? t('common.showLess') : t('common.showAll')}
		</button>
	{/if}
	<SourceCredit source={series.source} />
{/if}

<style>
	.year {
		margin: 0 0 var(--space-2);
	}

	.description {
		white-space: pre-line;
		max-width: 65ch;
		margin: var(--space-2) 0;
		overflow-wrap: anywhere;
	}

	.folded {
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
</style>
