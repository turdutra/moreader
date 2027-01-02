<script lang="ts">
	// A page whose code could not be loaded (the server is away or was restarted), or an address that is
	// no page. Without the code or the texts of the layout there is only src/error.html.
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { t } from '../lib/i18n/index.svelte';

	const missing = $derived(page.status === 404);
</script>

<svelte:head><title>moreader</title></svelte:head>

<div class="card" role="alert">
	{#if missing}
		<h1>{t('web.error.noPage')}</h1>
	{:else}
		<h1>{t('web.error.title')}</h1>
		<p>{t('web.error.help')}</p>
	{/if}
	<div class="row">
		{#if !missing}
			<button class="btn" type="button" onclick={() => location.reload()}>
				{t('common.retry')}
			</button>
		{/if}
		<!-- Loaded anew: what is broken may be what is here. -->
		<a class="btn secondary" href={resolve('/')} data-sveltekit-reload>
			{t('web.reader.backToLibrary')}
		</a>
	</div>
</div>

<style>
	.card {
		max-width: 40rem;
		margin: 2rem auto;
	}
</style>
