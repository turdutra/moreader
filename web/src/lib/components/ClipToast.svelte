<script lang="ts">
	// "Saved to your Journal · View", above whatever is on screen.
	import { resolve } from '$app/paths';
	import { t } from '../i18n/index.svelte';
	import { dismissToast, saved } from '../journal/saved.svelte';
</script>

{#if saved.toast || saved.error}
	<div class="clip-toast" data-testid="clip-toast">
		{#if saved.toast}
			<span role="status">{t('web.clippings.saved')}</span>
			<a href={resolve('/journal/clippings/[id]', { id: saved.toast.id })} onclick={dismissToast}>
				{t('web.clippings.view')}
			</a>
		{:else}
			<span class="error" role="alert">{saved.error}</span>
		{/if}
		<button type="button" aria-label={t('common.close')} onclick={dismissToast}>✕</button>
	</div>
{/if}

<style>
	.clip-toast {
		position: fixed;
		left: 50%;
		bottom: calc(1rem + var(--miniplayer-h, 0px) + env(safe-area-inset-bottom, 0px));
		transform: translateX(-50%);
		z-index: 50;
		display: flex;
		align-items: center;
		gap: 0.75rem;
		width: max-content;
		max-width: calc(100vw - 2rem);
		padding: 0.5rem 0.9rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius);
		background: var(--surface-raised);
		color: var(--text);
		box-shadow: var(--shadow-lg);
	}

	.error {
		color: var(--danger);
	}

	button {
		border: 0;
		background: none;
		color: var(--muted);
		cursor: pointer;
		padding: 0.2rem 0.4rem;
	}
</style>
