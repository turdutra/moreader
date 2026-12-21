<script lang="ts">
	// Admin: files no scan reads any more because they crashed or hung it. Nothing is shown when
	// there are none.
	import { listQuarantined, retryQuarantined, type QuarantinedFile } from '../api/admin';
	import { errorMessage } from '../format';
	import QuarantineList from './QuarantineList.svelte';

	/** Change it to read the list again. */
	let { refresh = 0 }: { refresh?: number } = $props();

	let files = $state<QuarantinedFile[]>([]);
	let busy = $state<Record<number, boolean>>({});
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);

	async function load() {
		try {
			files = await listQuarantined();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	$effect(() => {
		void refresh;
		void load();
	});

	async function retry(file: QuarantinedFile) {
		busy[file.id] = true;
		note = null;
		try {
			await retryQuarantined(file.id);
			note = `“${file.path}” will be read again: a scan of ${file.library} was requested.`;
			await load();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy[file.id] = false;
		}
	}
</script>

{#if files.length > 0 || error || note}
	<section class="card" aria-labelledby="quarantine-h">
		<h2 id="quarantine-h">Files set aside</h2>
		<p class="muted">
			Scans skip these files because reading them crashed or hung the server. They stay untouched on
			disk. Retry after replacing a broken file, or if the crash was not the file’s fault.
		</p>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		{#if note}<p class="alert ok" role="status">{note}</p>{/if}
		<QuarantineList {files} {busy} onretry={retry} />
	</section>
{/if}
