<script lang="ts">
	import DictionariesAdmin from '../../lib/components/DictionariesAdmin.svelte';
	import LibrariesAdmin from '../../lib/components/LibrariesAdmin.svelte';
	import UsersAdmin from '../../lib/components/UsersAdmin.svelte';
</script>

<svelte:head>
	<title>Admin · moreader</title>
</svelte:head>

<h1>Admin</h1>

<LibrariesAdmin />
<UsersAdmin />
<DictionariesAdmin />
