<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { ApiError } from '../../../lib/api/client';
	import { getProgress, type ProgressInfo } from '../../../lib/api/progress';
	import {
		fileContentUrl,
		getWork,
		listItemFiles,
		type FileInfo,
		type ItemInfo,
		type WorkDetail
	} from '../../../lib/api/works';
	import Cover from '../../../lib/components/Cover.svelte';
	import ReviewPanel from '../../../lib/components/ReviewPanel.svelte';
	import {
		basename,
		errorMessage,
		formatBytes,
		formatClock,
		formatDuration,
		groupCredits,
		joinNames,
		seriesLabel
	} from '../../../lib/format';
	import { openAudio, player, togglePlay } from '../../../lib/player/player.svelte';

	interface LoadedItem {
		item: ItemInfo;
		files: FileInfo[];
		error: string | null;
		/** My position in this item, if I started it. */
		progress: ProgressInfo | null;
	}

	let work = $state<WorkDetail | null>(null);
	let items = $state<LoadedItem[]>([]);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let loading = $state(true);

	const KIND_LABELS = { epub: 'EPUB', pdf: 'PDF', audio: 'Audiobook' } as const;

	async function loadFiles(item: ItemInfo): Promise<LoadedItem> {
		const progress = await getProgress(item.id).catch(() => null);
		try {
			return { item, files: await listItemFiles(item.id), error: null, progress };
		} catch (e) {
			return { item, files: [], error: errorMessage(e), progress };
		}
	}

	$effect(() => {
		const id = Number(page.params.id);
		let current = true;
		work = null;
		items = [];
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
				const detail = await getWork(id);
				const loaded = await Promise.all(detail.items.map(loadFiles));
				if (!current) return;
				work = detail;
				items = loaded;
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

	/** Same threshold as the server's Continue row (db::progress::FINISHED_PERCENT). */
	const FINISHED = 99;
	function inProgress(progress: ProgressInfo | null): boolean {
		return progress !== null && progress.percent > 0 && progress.percent < FINISHED;
	}

	const groups = $derived(work ? groupCredits(work.authors) : null);
	const byline = $derived(
		groups ? joinNames(groups.authors.length > 0 ? groups.authors : work!.authors) : ''
	);
</script>

<svelte:head>
	<title>{work ? `${work.title} · moreader` : 'moreader'}</title>
</svelte:head>

<p><a href={resolve('/')}>← Library</a></p>

{#if loading}
	<p class="muted" role="status">Loading…</p>
{:else if notFound}
	<div class="card">
		<h1>Book not found</h1>
		<p class="muted">It may have been removed from the library.</p>
	</div>
{:else if error}
	<p class="alert" role="alert">{error}</p>
{:else if work && groups}
	<article class="work">
		<div class="cover">
			<Cover
				workId={work.id}
				title={work.title}
				by={byline}
				hasCover={work.cover_url !== null && work.cover_url !== undefined}
				size="full"
				eager
			/>
		</div>

		<div class="info">
			<h1>{work.title}</h1>
			{#if work.subtitle}<p class="subtitle">{work.subtitle}</p>{/if}

			<dl class="meta">
				{#if groups.authors.length > 0}
					<dt>{groups.authors.length === 1 ? 'Author' : 'Authors'}</dt>
					<dd>{joinNames(groups.authors)}</dd>
				{/if}
				{#if groups.narrators.length > 0}
					<dt>Narrated by</dt>
					<dd>{joinNames(groups.narrators)}</dd>
				{/if}
				{#if groups.translators.length > 0}
					<dt>Translated by</dt>
					<dd>{joinNames(groups.translators)}</dd>
				{/if}
				{#if work.series}
					<dt>Series</dt>
					<dd>{seriesLabel(work.series)}</dd>
				{/if}
				{#if work.language}
					<dt>Language</dt>
					<dd>{work.language}</dd>
				{/if}
				{#if work.isbn}
					<dt>ISBN</dt>
					<dd>{work.isbn}</dd>
				{/if}
				{#if work.asin}
					<dt>ASIN</dt>
					<dd>{work.asin}</dd>
				{/if}
			</dl>

			{#if work.description}
				<!-- Plain text only: never {@html}. Line breaks come from the CSS. -->
				<p class="description">{work.description}</p>
			{/if}
		</div>
	</article>

	<h2>Formats</h2>
	{#each items as { item, files, error: filesError, progress } (item.id)}
		<section class="card item" aria-label={KIND_LABELS[item.kind]}>
			<div class="item-head">
				<h3>{KIND_LABELS[item.kind]}</h3>
				{#if item.kind === 'audio' && item.duration_s}
					<span class="muted">{formatDuration(item.duration_s)} h</span>
				{:else if item.pages}
					<span class="muted">{item.pages} pages</span>
				{/if}
				{#if item.files_count > 1}<span class="muted">{item.files_count} files</span>{/if}
				{#if item.missing}<span class="flag">missing</span>{/if}
			</div>

			{#if filesError}
				<p class="alert" role="alert">{filesError}</p>
			{/if}

			{#if !item.missing}
				<div class="actions">
					{#if item.kind === 'audio'}
						{#if player.itemId === item.id && player.status === 'ready'}
							<button class="btn" onclick={() => togglePlay()}>
								{player.playing ? 'Pause' : 'Resume'}
							</button>
						{:else}
							<button class="btn" onclick={() => openAudio(item.id, { autoplay: true })}>
								{#if inProgress(progress)}
									Continue at {Math.round(progress?.percent ?? 0)}%{#if progress?.position_s}
										({formatClock(progress.position_s)}){/if}
								{:else}
									Listen
								{/if}
							</button>
						{/if}
					{:else}
						<a class="btn" href={resolve('/read/[itemId]', { itemId: String(item.id) })}>
							{#if inProgress(progress)}
								Continue at {Math.round(progress?.percent ?? 0)}%
							{:else}
								Read
							{/if}
						</a>
					{/if}
					{#if progress && progress.percent >= FINISHED}
						<span class="muted">Finished</span>
					{/if}
				</div>
			{/if}

			<ul class="files">
				{#each files as file (file.id)}
					<li>
						<span class="fname">{basename(file.path)}</span>
						<span class="muted size">{formatBytes(file.size)}</span>
						{#if file.missing}
							<span class="flag">missing</span>
						{:else}
							<!-- eslint-disable svelte/no-navigation-without-resolve -- a file of the API, not a page -->
							<a
								class="btn secondary small"
								href={fileContentUrl(file.id, true)}
								data-sveltekit-reload
								download
							>
								Download<span class="visually-hidden"> {basename(file.path)}</span>
							</a>
							<!-- eslint-enable svelte/no-navigation-without-resolve -->
						{/if}
					</li>
				{/each}
			</ul>
		</section>
	{/each}

	<ReviewPanel workId={work.id} title={work.title} />
{/if}

<style>
	.work {
		display: grid;
		grid-template-columns: minmax(9rem, 16rem) 1fr;
		gap: 1.5rem 2rem;
		margin-bottom: 1.5rem;
		align-items: start;
	}

	@media (max-width: 36rem) {
		.work {
			grid-template-columns: 1fr;
		}

		.cover {
			max-width: 12rem;
		}
	}

	h1 {
		margin-bottom: 0.25rem;
		overflow-wrap: anywhere;
	}

	h3 {
		margin: 0;
		font-size: 1rem;
	}

	.subtitle {
		margin: 0 0 1rem;
		font-size: 1.1rem;
		color: var(--muted);
	}

	.meta {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.25rem 1rem;
		margin: 0 0 1rem;
	}

	dt {
		color: var(--muted);
	}

	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}

	.description {
		white-space: pre-line;
		max-width: 65ch;
		overflow-wrap: anywhere;
	}

	.item {
		display: grid;
		gap: 0.75rem;
	}

	.item-head {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.75rem;
		align-items: baseline;
	}

	.flag {
		color: var(--danger);
		border: 1px solid var(--danger);
		border-radius: 999px;
		padding: 0 0.5rem;
		font-size: 0.75rem;
		font-weight: 600;
		text-transform: uppercase;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		align-items: center;
	}

	.files {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.files li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.75rem;
		align-items: center;
		padding: 0.4rem 0;
	}

	.files li + li {
		border-top: 1px solid var(--border);
	}

	.fname {
		flex: 1 1 12rem;
		overflow-wrap: anywhere;
	}

	.size {
		font-variant-numeric: tabular-nums;
		font-size: 0.9rem;
	}
</style>
