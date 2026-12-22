<script lang="ts">
	// "From AniList" under a description that came from there (ADR 0029).
	import type { Source } from '../api/works';
	import { t } from '../i18n/index.svelte';
	import { anilistUrl } from '../similar';

	let { source }: { source?: Source | null } = $props();

	const href = $derived(source?.provider === 'anilist' ? anilistUrl(source.url) : null);
</script>

{#if source && href}
	<p class="source">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- another site -->
		<a {href} target="_blank" rel="noopener noreferrer">
			{t('common.fromSource', { name: source.name })}
		</a>
	</p>
{/if}

<style>
	.source {
		margin: 0 0 var(--space-3);
		font-size: var(--text-sm);
	}
</style>
