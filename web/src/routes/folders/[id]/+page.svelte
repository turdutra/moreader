<script lang="ts">
	// The old address of a folder (ADR 0036): the Library filtered by that shelf, or with the
	// filter of the smart folder.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { getCollection } from '../../../lib/api/organise';
	import { t } from '../../../lib/i18n/index.svelte';
	import { folderAddress } from '../../../lib/library/oldAddress';

	onMount(async () => {
		const id = Number(page.params.id);
		let to: string = resolve('/');
		try {
			if (Number.isInteger(id) && id > 0) to = folderAddress(await getCollection(id));
		} catch {
			// Gone, or never mine: the Library.
		}
		void goto(to, { replace: true });
	});
</script>

<p class="muted" role="status">{t('common.loading')}</p>
