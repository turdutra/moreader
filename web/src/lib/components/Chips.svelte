<script lang="ts">
	// A row of small labels (genres, tags, age rating). Text only, never HTML.
	interface Props {
		items: string[];
		/** What the chips are, for screen readers ("Genres"). */
		label: string;
		tone?: 'plain' | 'accent';
		/** What a chip shows (a genre's name for its slug). */
		text?: (item: string) => string;
		/** Where a tap on a chip leads. */
		href?: (item: string) => string;
	}

	let { items, label, tone = 'plain', text = (item) => item, href }: Props = $props();
</script>

{#if items.length > 0}
	<ul class="chips" aria-label={label}>
		{#each items as item (item)}
			<li class={{ accent: tone === 'accent' }}>
				{#if href}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
					<a href={href(item)}>{text(item)}</a>
				{:else}
					{text(item)}
				{/if}
			</li>
		{/each}
	</ul>
{/if}

<style>
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		list-style: none;
		margin: 0 0 0.75rem;
		padding: 0;
	}

	li {
		padding: 0.05rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: 999px;
		font-size: 0.8rem;
		background: var(--surface);
		color: var(--muted);
	}

	a {
		color: inherit;
		text-decoration: none;
	}

	a:hover {
		color: var(--accent);
	}

	li.accent {
		color: var(--accent);
		border-color: var(--accent);
	}
</style>
