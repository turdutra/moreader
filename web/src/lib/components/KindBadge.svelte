<script lang="ts">
	import type { ItemKind } from '../api/works';

	let { kinds, missing = false }: { kinds: ItemKind[]; missing?: boolean } = $props();

	const hasAudio = $derived(kinds.includes('audio'));
	const hasText = $derived(kinds.some((k) => k !== 'audio'));
	// "ebook" covers EPUB and PDF; the format itself shows on the work page.
	const label = $derived(hasAudio && hasText ? 'both' : hasAudio ? 'audiobook' : 'ebook');
</script>

<span class="badges">
	<span class="badge {label}" data-testid="kind-badge">{label}</span>
	{#if missing}<span class="badge missing" data-testid="missing-badge">missing</span>{/if}
</span>

<style>
	.badges {
		display: inline-flex;
		flex-wrap: wrap;
		gap: 0.3rem;
	}

	.badge {
		display: inline-block;
		padding: 0.05rem 0.5rem;
		border-radius: 999px;
		border: 1px solid var(--border);
		font-size: 0.72rem;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.03em;
		color: var(--muted);
		background: var(--surface);
	}

	.audiobook {
		color: var(--accent);
		border-color: var(--accent);
	}

	.both {
		color: var(--ok);
		border-color: var(--ok);
	}

	.missing {
		color: var(--danger);
		border-color: var(--danger);
	}
</style>
