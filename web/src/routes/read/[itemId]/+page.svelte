<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { ApiError } from '../../../lib/api/client';
	import {
		getItem,
		getProgress,
		type ItemDetail,
		type ProgressInfo
	} from '../../../lib/api/progress';
	import { fileContentUrl, listItemFiles, type FileInfo } from '../../../lib/api/works';
	import EpubReader from '../../../lib/components/EpubReader.svelte';
	import PdfReader from '../../../lib/components/PdfReader.svelte';
	import { errorMessage } from '../../../lib/format';
	import { openAudio } from '../../../lib/player/player.svelte';

	let item = $state<ItemDetail | null>(null);
	let file = $state<FileInfo | null>(null);
	let initial = $state<ProgressInfo | null>(null);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let loading = $state(true);

	$effect(() => {
		const id = Number(page.params.itemId);
		let current = true;
		item = null;
		file = null;
		initial = null;
		error = null;
		notFound = false;
		loading = true;
		if (!Number.isInteger(id) || id < 1) {
			notFound = true;
			loading = false;
			return;
		}
		(async () => {
			try {
				const [detail, files, progress] = await Promise.all([
					getItem(id),
					listItemFiles(id),
					getProgress(id).catch(() => null)
				]);
				if (!current) return;
				item = detail;
				file = files.find((f) => !f.missing) ?? null;
				initial = progress;
			} catch (e) {
				if (!current) return;
				if (e instanceof ApiError && e.status === 404) notFound = true;
				else error = errorMessage(e);
			} finally {
				if (current) loading = false;
			}
		})();
		return () => {
			current = false;
		};
	});

	const backHref = $derived(
		item ? resolve('/works/[id]', { id: String(item.work_id) }) : resolve('/')
	);
</script>

<svelte:head>
	<title>{item ? `${item.work_title} · moreader` : 'Reader · moreader'}</title>
</svelte:head>

{#if loading}
	<p class="muted" role="status">Loading…</p>
{:else if notFound}
	<div class="card">
		<h1>Book not found</h1>
		<p class="muted">It may have been removed from the library.</p>
		<a class="btn" href={resolve('/')}>Back to the library</a>
	</div>
{:else if error}
	<p class="alert" role="alert">{error}</p>
{:else if item && !file}
	<div class="card">
		<h1>{item.work_title}</h1>
		<p class="muted">The file is not on disk right now. Ask an administrator to run a scan.</p>
		<a class="btn" href={backHref}>Back to the book</a>
	</div>
{:else if item && file}
	{#if item.kind === 'epub'}
		{#key item.id}
			<EpubReader
				itemId={item.id}
				fileUrl={fileContentUrl(file.id)}
				title={item.work_title}
				{backHref}
				{initial}
			/>
		{/key}
	{:else if item.kind === 'pdf'}
		{#key item.id}
			<PdfReader
				itemId={item.id}
				fileUrl={fileContentUrl(file.id)}
				title={item.work_title}
				{backHref}
				{initial}
			/>
		{/key}
	{:else}
		<div class="card">
			<h1>{item.work_title}</h1>
			<p class="muted">This is an audiobook: listen to it instead of reading it.</p>
			<button class="btn" onclick={() => item && openAudio(item.id, { autoplay: true })}>
				Listen
			</button>
			<a class="btn secondary" href={backHref}>Back to the book</a>
		</div>
	{/if}
{/if}
