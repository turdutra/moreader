<script lang="ts">
	import { page } from '$app/state';
	import ClippingsWall from '../../../../lib/components/journal/ClippingsWall.svelte';

	const id = $derived(page.params.id ?? null);
</script>

{#key id}
	<ClippingsWall focus={id} />
{/key}
