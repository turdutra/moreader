<script lang="ts">
	import type { ItemKind } from '../api/works';
	import { t } from '../i18n/index.svelte';

	let { kinds, missing = false }: { kinds: ItemKind[]; missing?: boolean } = $props();

	// The server also sends comic, mobi and fb2 (ADR 0012); the generated type will say so after the merge.
	const all = $derived(kinds as string[]);
	const hasAudio = $derived(all.includes('audio'));
	const text = $derived(all.filter((k) => k !== 'audio'));
	const hasText = $derived(text.length > 0);
	// "ebook" covers EPUB, PDF, MOBI and FB2; the format itself shows on the work page.
	const label = $derived(
		hasAudio && hasText
			? 'both'
			: hasAudio
				? 'audiobook'
				: hasText && text.every((k) => k === 'comic')
					? 'comic'
					: 'ebook'
	);
</script>

<span class="badges">
	<span class="badge {label}" data-testid="kind-badge">{t(`web.badge.${label}`)}</span>
	{#if missing}<span class="badge missing" data-testid="missing-badge">
			{t('web.badge.missing')}
		</span>{/if}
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

	.comic {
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
