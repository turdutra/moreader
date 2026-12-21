<script lang="ts">
	// Timeline | Clippings.
	import { resolve } from '$app/paths';
	import { t } from '../../i18n/index.svelte';

	let { active }: { active: 'timeline' | 'clippings' } = $props();
</script>

<nav class="tabs" aria-label={t('web.journal.viewLabel')}>
	<a href={resolve('/journal')} aria-current={active === 'timeline' ? 'page' : undefined}>
		{t('web.journal.timeline')}
	</a>
	<a
		href={resolve('/journal/clippings')}
		aria-current={active === 'clippings' ? 'page' : undefined}
	>
		{t('web.clippings.title')}
	</a>
</nav>

<style>
	.tabs {
		display: inline-flex;
		border: 1px solid var(--border);
		border-radius: 8px;
		overflow: hidden;
		margin-bottom: 1rem;
	}

	a {
		padding: 0.35rem 1rem;
		color: var(--text);
		text-decoration: none;
		font-weight: 600;
	}

	a + a {
		border-left: 1px solid var(--border);
	}

	a[aria-current='page'] {
		background: var(--accent);
		color: var(--accent-text);
	}
</style>
