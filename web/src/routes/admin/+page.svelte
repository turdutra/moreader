<script lang="ts">
	import DictionariesAdmin from '../../lib/components/DictionariesAdmin.svelte';
	import LibrariesAdmin from '../../lib/components/LibrariesAdmin.svelte';
	import UsersAdmin from '../../lib/components/UsersAdmin.svelte';
	import VoiceModelsAdmin from '../../lib/components/VoiceModelsAdmin.svelte';
	import { t } from '../../lib/i18n/index.svelte';
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.admin') })}</title>
</svelte:head>

<h1>{t('common.admin')}</h1>

<LibrariesAdmin />
<UsersAdmin />
<DictionariesAdmin />
<VoiceModelsAdmin />
