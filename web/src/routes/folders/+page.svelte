<script lang="ts">
	import { t } from '../../lib/i18n/index.svelte';
	import { folders } from '../../lib/organise/folders.svelte';

	const mine = $derived(folders.list.filter((f) => f.mine));
	const shared = $derived(folders.list.filter((f) => !f.mine));
</script>

<h1>{t('common.folders')}</h1>
<p class="muted">{t('web.folders.intro')}</p>

{#if folders.loaded}
	<p>
		{shared.length > 0
			? t('web.folders.youHaveShared', { count: mine.length, shared: shared.length })
			: t('web.folders.youHave', { count: mine.length })}
	</p>
	<ul class="hints muted">
		<li><strong>{t('web.folders.folderKind')}</strong>{t('web.folders.folderKindText')}</li>
		<li><strong>{t('web.folders.listKind')}</strong>{t('web.folders.listKindText')}</li>
		<li><strong>{t('web.folders.smartKind')}</strong>{t('web.folders.smartKindText')}</li>
	</ul>
{/if}

<style>
	.hints {
		padding-left: 1.2rem;
	}
</style>
