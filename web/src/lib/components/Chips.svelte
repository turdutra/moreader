<script lang="ts">
	// A row of small labels (genres, tags, age rating). Text only, never HTML.
	interface Props {
		items: string[];
		/** What the chips are, for screen readers ("Genres"). */
		label: string;
		tone?: 'plain' | 'accent';
	}

	let { items, label, tone = 'plain' }: Props = $props();
</script>

{#if items.length > 0}
	<ul class="chips" aria-label={label}>
		{#each items as item (item)}
			<li class={{ accent: tone === 'accent' }}>{item}</li>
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

	li.accent {
		color: var(--accent);
		border-color: var(--accent);
	}
</style>
