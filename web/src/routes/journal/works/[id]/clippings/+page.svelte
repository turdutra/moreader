<script lang="ts">
	import { page } from '$app/state';
	import BookClippings from '../../../../../lib/components/journal/BookClippings.svelte';

	const id = $derived(Number(page.params.id));
</script>

{#key id}
	<BookClippings workId={id} />
{/key}
