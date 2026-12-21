<script lang="ts">
	// While visiting a clipping: says the saved place is kept, and offers the way back (and, for
	// audio, "Continue from here").
	import { t } from '../i18n/index.svelte';
	import { goBack, visiting } from '../reader/visit.svelte';

	interface Props {
		itemId: number | null;
		/** Audio: listening on from here has to be said. */
		oncontinue?: () => void;
	}

	let { itemId, oncontinue }: Props = $props();
</script>

{#if visiting(itemId)}
	<div class="visit" data-testid="visit-banner">
		<span role="status">{t('web.clippings.visiting')}</span>
		{#if oncontinue}
			<button class="btn small" type="button" onclick={oncontinue}>
				{t('web.clippings.continueHere')}
			</button>
		{/if}
		<button class="btn small secondary" type="button" onclick={() => goBack(itemId)}>
			{t('web.clippings.backToPlace')}
		</button>
	</div>
{/if}

<style>
	.visit {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		justify-content: center;
		width: max-content;
		max-width: calc(100% - 1rem);
		margin: 0 auto;
		padding: 0.35rem 0.75rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius);
		background: var(--surface-raised);
		color: var(--text);
		font-size: var(--text-sm);
		box-shadow: var(--shadow-md);
		pointer-events: auto;
	}
</style>
