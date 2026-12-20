<script lang="ts">
	import { folders } from '../../lib/organise/folders.svelte';

	const mine = $derived(folders.list.filter((f) => f.mine));
	const shared = $derived(folders.list.filter((f) => !f.mine));
</script>

<h1>Folders</h1>
<p class="muted">
	Folders, reading lists and smart folders are only your way of sorting the library: they never
	change the files. Pick one on the left, or make a new one.
</p>

{#if folders.loaded}
	<p>
		You have {mine.length}
		{mine.length === 1 ? 'folder' : 'folders'}{#if shared.length > 0}, and {shared.length}
			shared with you{/if}.
	</p>
	<ul class="hints muted">
		<li><strong>Folder</strong>: books you put in it, sorted the way you like.</li>
		<li><strong>Reading list</strong>: books in an order you choose, numbered.</li>
		<li>
			<strong>Smart folder</strong>: a saved filter. It always shows the books that match now.
		</li>
	</ul>
{/if}

<style>
	.hints {
		padding-left: 1.2rem;
	}
</style>
