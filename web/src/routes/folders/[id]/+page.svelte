<script lang="ts">
	// The old address of a folder (ADR 0036): the Library filtered by that shelf, or with the
	// filter of the smart folder (not when that names a shelf that is gone: this page says so).
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { getCollection, listCollections } from '../../../lib/api/organise';
	import { t } from '../../../lib/i18n/index.svelte';
	import { folderAddress } from '../../../lib/library/oldAddress';
	import { namesGoneShelf } from '../../../lib/library/shelves';

	/** The name of a saved filter that cannot be applied. */
	let broken = $state<string | null>(null);

	onMount(async () => {
		const id = Number(page.params.id);
		let to: string = resolve('/');
		try {
			if (Number.isInteger(id) && id > 0) {
				const folder = await getCollection(id);
				if (folder.kind === 'smart' && namesGoneShelf(folder.filter, await listCollections())) {
					broken = folder.name;
					return;
				}
				to = folderAddress(folder);
			}
		} catch {
			// Gone, or never mine: the Library.
		}
		void goto(to, { replace: true });
	});
</script>

{#if broken !== null}
	<p class="alert warning" role="alert">{t('common.savedFilterShelfGone', { name: broken })}</p>
	<p><a href={resolve('/')}>{t('common.library')}</a></p>
{:else}
	<p class="muted" role="status">{t('common.loading')}</p>
{/if}
