<script lang="ts">
	// "Books | Series" above the library and series lists. Each tab is its own page, so the choice
	// lives in the URL; the search text and the library filter carry over.
	import { t } from '../i18n/index.svelte';
	import { libraryHref } from '../url';
	import { seriesHref } from '../series';

	interface Props {
		active: 'books' | 'series';
		q?: string;
		library?: number | null;
	}

	let { active, q = '', library = null }: Props = $props();

	const booksTo = $derived(libraryHref({ q, kind: null, library }));
	const seriesTo = $derived(seriesHref({ q, library }));
</script>

<nav class="tabs" aria-label={t('web.tabs.libraryView')}>
	<!-- eslint-disable svelte/no-navigation-without-resolve -- in-app paths with a query string -->
	<a href={booksTo} aria-current={active === 'books' ? 'page' : undefined}>{t('web.tabs.books')}</a>
	<a href={seriesTo} aria-current={active === 'series' ? 'page' : undefined}>
		{t('common.series')}
	</a>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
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
