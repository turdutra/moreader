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
	import { splitItem } from '../../../lib/api/metadata';
	import type { ComicWorkDetail } from '../../../lib/api/comics';
	import Chips from '../../../lib/components/Chips.svelte';
	import ReadingDirection from '../../../lib/components/ReadingDirection.svelte';
	import { kindLabel } from '../../../lib/reader/route';
	import { formatNumber } from '../../../lib/series';
	import Cover from '../../../lib/components/Cover.svelte';
	import ReviewPanel from '../../../lib/components/ReviewPanel.svelte';
	import SendToEreader from '../../../lib/components/SendToEreader.svelte';
	import WorkAdmin from '../../../lib/components/WorkAdmin.svelte';
	import WorkOrganise from '../../../lib/components/WorkOrganise.svelte';
	import { canSend, sendToEreaderEnabled } from '../../../lib/api/organise';
	import { organisationOn } from '../../../lib/organise/folders.svelte';
	import { session } from '../../../lib/session.svelte';
	import {
		basename,
		errorMessage,
		formatBytes,
		formatClock,
		formatDuration,
		groupCredits,
		joinNames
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

	async function loadFiles(item: ItemInfo): Promise<LoadedItem> {
		const progress = await getProgress(item.id).catch(() => null);
		try {
			return { item, files: await listItemFiles(item.id), error: null, progress };
		} catch (e) {
			return { item, files: [], error: errorMessage(e), progress };
		}
	}

	/** Load a work and the files of its items. */
	async function fetchAll(id: number): Promise<{ detail: WorkDetail; loaded: LoadedItem[] }> {
		const detail = await getWork(id);
		return { detail, loaded: await Promise.all(detail.items.map(loadFiles)) };
	}

	$effect(() => {
		const id = Number(page.params.id);
		let current = true;
		work = null;
		items = [];
		error = null;
		notFound = false;
		loading = true;
		splitNote = null;
		if (!Number.isInteger(id) || id < 1) {
			notFound = true;
			loading = false;
			return;
		}
		(async () => {
			try {
				const { detail, loaded } = await fetchAll(id);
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

	/** The work changed (an edit, a match, a merge): load it again without the spinner. */
	async function reload() {
		const id = Number(page.params.id);
		try {
			const { detail, loaded } = await fetchAll(id);
			work = detail;
			items = loaded;
			error = null;
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) notFound = true;
			else error = errorMessage(e);
		}
	}

	const isAdmin = $derived(session.user?.role === 'admin');
	const organise = $derived(organisationOn());
	const sendEnabled = $derived(organise && sendToEreaderEnabled(session.info));
	let splitting = $state<number | null>(null);
	let splitBusy = $state(false);
	let splitNote = $state<{ text: string; workId?: number } | null>(null);

	async function split(itemId: number) {
		splitBusy = true;
		try {
			const done = await splitItem(itemId);
			splitting = null;
			splitNote = { text: 'Moved to its own book:', workId: done.work_id };
			await reload();
		} catch (e) {
			splitNote = { text: errorMessage(e) };
		} finally {
			splitBusy = false;
		}
	}

	// The fields ADR 0012 adds (volume, chapter, direction, genres, tags, age rating).
	const comic = $derived(work as ComicWorkDetail | null);
	const isComic = $derived((work?.items ?? []).some((i) => (i.kind as string) === 'comic'));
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
				version={work.updated_at}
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
					<dd>
						<a href={resolve('/series/[id]', { id: String(work.series.id) })}>{work.series.name}</a>
						{#if work.series.index !== null && work.series.index !== undefined}
							#{work.series.index}
						{/if}
					</dd>
				{/if}
				{#if comic?.volume_number !== null && comic?.volume_number !== undefined}
					<dt>Volume</dt>
					<dd>{formatNumber(comic.volume_number)}</dd>
				{/if}
				{#if comic?.chapter_number !== null && comic?.chapter_number !== undefined}
					<dt>Chapter</dt>
					<dd>{formatNumber(comic.chapter_number)}</dd>
				{/if}
				{#if isComic}
					<dt>Reading direction</dt>
					<dd>
						<ReadingDirection
							workId={work.id}
							value={comic?.reading_direction}
							canEdit={isAdmin}
							onchanged={reload}
						/>
					</dd>
				{/if}
				{#if work.language}
					<dt>Language</dt>
					<dd>{work.language}</dd>
				{/if}
				{#if work.published_year}
					<dt>Published</dt>
					<dd>{work.published_year}</dd>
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

			<Chips items={comic?.age_rating ? [comic.age_rating] : []} label="Age rating" tone="accent" />
			<Chips items={comic?.genres ?? []} label="Genres" />
			<Chips items={comic?.tags ?? []} label="Tags" />

			{#if work.description}
				<!-- Plain text only: never {@html}. Line breaks come from the CSS. -->
				<p class="description">{work.description}</p>
			{/if}

			{#if organise}<WorkOrganise {work} />{/if}
		</div>
	</article>

	{#if isAdmin}
		<WorkAdmin {work} onchanged={reload} />
	{/if}

	<h2>Formats</h2>
	{#if splitNote}
		<p class="alert ok" role="status">
			{splitNote.text}
			{#if splitNote.workId}
				<a href={resolve('/works/[id]', { id: String(splitNote.workId) })}>open it</a>
			{/if}
		</p>
	{/if}
	{#each items as { item, files, error: filesError, progress } (item.id)}
		<section class="card item" aria-label={kindLabel(item.kind)}>
			<div class="item-head">
				<h3>{kindLabel(item.kind)}</h3>
				{#if item.kind === 'audio' && item.duration_s}
					<span class="muted">{formatDuration(item.duration_s)} h</span>
				{:else if item.pages}
					<span class="muted">{item.pages} pages</span>
				{/if}
				{#if item.files_count > 1}<span class="muted">{item.files_count} files</span>{/if}
				{#if item.missing}<span class="flag">missing</span>{/if}
				{#if isAdmin && work.items.length > 1}
					<span class="spacer"></span>
					{#if splitting === item.id}
						<span class="muted small">Move this format to a new book?</span>
						<button class="btn small" disabled={splitBusy} onclick={() => split(item.id)}>
							Split
						</button>
						<button class="btn secondary small" onclick={() => (splitting = null)}>Cancel</button>
					{:else}
						<button class="btn secondary small" onclick={() => (splitting = item.id)}>
							Split into its own book
						</button>
					{/if}
				{/if}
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
					{#if sendEnabled && canSend(item.kind)}
						<SendToEreader {files} />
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

	.spacer {
		flex: 1;
	}

	.small {
		font-size: 0.85rem;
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
