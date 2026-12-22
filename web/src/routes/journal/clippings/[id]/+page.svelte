<script lang="ts">
	// A link to one clipping: on to its book's clippings, at that one.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { getClipping } from '../../../../lib/api/journal';
	import { errorMessage } from '../../../../lib/format';
	import { t } from '../../../../lib/i18n/index.svelte';
	import { clippingsHref } from '../../../../lib/journal/url';

	let error = $state<string | null>(null);

	$effect(() => {
		const id = page.params.id ?? '';
		let current = true;
		error = null;
		getClipping(id).then(
			(c) => {
				if (!current) return;
				// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
				void goto(clippingsHref(c.work.id, { clipping: c.id }), { replace: true });
			},
			(e) => {
				if (current) error = errorMessage(e);
			}
		);
		return () => {
			current = false;
		};
	});
</script>

{#if error}
	<p class="alert" role="alert">{error}</p>
	<p><a href={resolve('/journal')}>{t('web.clippings.backJournal')}</a></p>
{:else}
	<p class="muted" role="status">{t('common.loading')}</p>
{/if}
