<script lang="ts">
	// "Books · Series · Folders": the three views of the Library (ADR 0023). Each link carries what
	// that view had last.
	import { t } from '../i18n/index.svelte';
	import type { LibraryView } from '../library/view';

	interface Props {
		active: LibraryView;
		hrefs: Record<LibraryView, string>;
		/** Folders exist on this server. */
		folders?: boolean;
	}

	let { active, hrefs, folders = true }: Props = $props();

	const views = $derived<{ id: LibraryView; label: string }[]>([
		{ id: 'books', label: t('web.tabs.books') },
		{ id: 'series', label: t('common.series') },
		...(folders ? [{ id: 'folders' as const, label: t('common.folders') }] : [])
	]);
</script>

<nav class="tabs" aria-label={t('web.tabs.libraryView')}>
	{#each views as view (view.id)}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- in-app paths -->
		<a href={hrefs[view.id]} aria-current={active === view.id ? 'page' : undefined}>
			{view.label}
		</a>
	{/each}
</nav>

<style>
	.tabs {
		display: inline-flex;
		border: 1px solid var(--border);
		border-radius: 8px;
		overflow: hidden;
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
