<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { ApiError } from '../../../lib/api/client';
	import {
		getItem,
		getProgress,
		type ItemDetail,
		type ProgressInfo
	} from '../../../lib/api/progress';
	import { fileContentUrl, getWork, listItemFiles, type FileInfo } from '../../../lib/api/works';
	import { listAnnotations, reader2Supported } from '../../../lib/api/reader2';
	import { getClipping } from '../../../lib/api/journal';
	import { spotOf, type Spot } from '../../../lib/journal/clippings';
	import { spotAt } from '../../../lib/journal/words';
	import { clippingsHref } from '../../../lib/journal/url';
	import { session } from '../../../lib/session.svelte';
	import { getSeries, type ComicWorkDetail, type SeriesDetail } from '../../../lib/api/comics';
	import ComicReader from '../../../lib/components/ComicReader.svelte';
	import EpubReader from '../../../lib/components/EpubReader.svelte';
	import PdfReader from '../../../lib/components/PdfReader.svelte';
	import { errorMessage } from '../../../lib/format';
	import { t } from '../../../lib/i18n/index.svelte';
	import { openAudio } from '../../../lib/player/player.svelte';
	import { bookFileHint, readerFor } from '../../../lib/reader/route';
	import { entryLabel, nextWork } from '../../../lib/series';

	let item = $state<ItemDetail | null>(null);
	let file = $state<FileInfo | null>(null);
	let initial = $state<ProgressInfo | null>(null);
	/** For a comic: its work (reading direction) and series (the next volume). Best effort. */
	let comicWork = $state<ComicWorkDetail | null>(null);
	let series = $state<SeriesDetail | null>(null);
	/** For ebooks and PDFs: the work's language (dictionary, read aloud). Best effort. */
	let workLanguage = $state<string | null>(null);
	/** Opened from a clipping (`?clipping=<id>`): where in the book. */
	let spot = $state.raw<Spot | null>(null);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let loading = $state(true);
	/** `?look=1`: "Just look" (ADR 0039), nothing is kept. */
	const look = $derived(page.url.searchParams.get('look') === '1');

	$effect(() => {
		const id = Number(page.params.itemId);
		// `?annotation=<id>`: open at that highlight or bookmark instead of the saved position.
		const wanted = page.url.searchParams.get('annotation');
		const clip = page.url.searchParams.get('clipping');
		// `?at=<locator>`: the place of a looked-up word (ADR 0039).
		const at = spotAt(page.url.searchParams.get('at'));
		let current = true;
		item = null;
		file = null;
		initial = null;
		comicWork = null;
		series = null;
		workLanguage = null;
		spot = null;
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
				const [detail, files, saved, marks, linked] = await Promise.all([
					getItem(id),
					listItemFiles(id),
					getProgress(id).catch(() => null),
					wanted ? listAnnotations(id).catch(() => []) : Promise.resolve([]),
					// A link to a clipping that is gone opens the book where it was left.
					clip ? getClipping(clip).catch(() => null) : Promise.resolve(null)
				]);
				const mark = marks.find((a) => a.id === wanted);
				const progress = mark
					? ({ ...saved, item_id: id, locator: mark.locator } as ProgressInfo)
					: saved;
				if (!current) return;
				let loadedWork: ComicWorkDetail | null = null;
				let loadedSeries: SeriesDetail | null = null;
				let language: string | null = null;
				const reader = readerFor(detail.kind);
				if (reader === 'ebook' || reader === 'pdf') {
					// Only a reader-2 server has something that needs it.
					if (untrack(() => reader2Supported(session.info))) {
						language = (await getWork(detail.work_id).catch(() => null))?.language ?? null;
						if (!current) return;
					}
				}
				if (readerFor(detail.kind) === 'comic') {
					loadedWork = await getWork(detail.work_id).catch(() => null);
					if (loadedWork?.series)
						loadedSeries = await getSeries(loadedWork.series.id).catch(() => null);
					if (!current) return;
				}
				item = detail;
				file = files.find((f) => !f.missing) ?? null;
				initial = progress;
				spot = linked && linked.item_id === id ? spotOf(linked) : at;
				if (reader === 'audio' && spot?.position != null)
					void openAudio(id, { autoplay: true, moment: { at: spot.position, span: spot.span } });
				else if (reader === 'audio' && untrack(() => look))
					void openAudio(id, { autoplay: true, look: true });
				comicWork = loadedWork;
				series = loadedSeries;
				workLanguage = language;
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

	const reader = $derived(item ? readerFor(item.kind) : null);
	const upcoming = $derived.by(() => {
		const following = item && series ? nextWork(series.works, item.work_id) : null;
		if (!following || typeof following.item_id !== 'number') return null;
		return {
			// Looking goes on into the next volume.
			href:
				resolve('/read/[itemId]', { itemId: String(following.item_id) }) + (look ? '?look=1' : ''),
			label: entryLabel(following) || following.title,
			itemId: following.item_id
		};
	});
	const seriesHref = $derived(series ? resolve('/series/[id]', { id: String(series.id) }) : null);

	const backHref = $derived(
		spot && !spot.id
			? resolve('/journal/words')
			: spot && item
				? clippingsHref(item.work_id, { clipping: spot.id })
				: item
					? resolve('/works/[id]', { id: String(item.work_id) })
					: resolve('/')
	);
</script>

<svelte:head>
	<title
		>{t('web.pageTitle.suffix', { page: item ? item.work_title : t('common.readerTitle') })}</title
	>
</svelte:head>

{#if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if notFound}
	<div class="card">
		<h1>{t('web.book.notFound')}</h1>
		<p class="muted">{t('web.series.removed')}</p>
		<a class="btn" href={resolve('/')}>{t('web.reader.backToLibrary')}</a>
	</div>
{:else if error}
	<p class="alert" role="alert">{error}</p>
{:else if item && !file}
	<div class="card">
		<h1>{item.work_title}</h1>
		<p class="muted">{t('web.reader.fileGone')}</p>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, or an in-app path -->
		<a class="btn" href={backHref}>{t('web.reader.backToBook')}</a>
	</div>
{:else if item && file}
	{#if reader === 'ebook'}
		<!-- EPUB, and MOBI/AZW3/FB2 (ADR 0012): foliate-js opens them all -->
		{#key `${item.id}:${look}`}
			<EpubReader
				itemId={item.id}
				fileUrl={fileContentUrl(file.id)}
				fileHint={bookFileHint(item.kind, file.path)}
				title={item.work_title}
				{backHref}
				{initial}
				workId={item.work_id}
				{workLanguage}
				{spot}
				{look}
				fromListening={page.url.searchParams.has('instep')}
			/>
		{/key}
	{:else if reader === 'comic'}
		{#key `${item.id}:${look}`}
			<ComicReader
				itemId={item.id}
				title={item.work_title}
				{backHref}
				{initial}
				workId={item.work_id}
				seriesId={series?.id ?? comicWork?.series?.id ?? null}
				direction={comicWork?.reading_direction ?? series?.reading_direction ?? null}
				next={upcoming}
				{seriesHref}
				{spot}
				{look}
			/>
		{/key}
	{:else if reader === 'pdf'}
		{#key `${item.id}:${look}`}
			<PdfReader
				itemId={item.id}
				fileUrl={fileContentUrl(file.id)}
				title={item.work_title}
				{backHref}
				{initial}
				workId={item.work_id}
				{workLanguage}
				{spot}
				{look}
			/>
		{/key}
	{:else if reader === 'unsupported'}
		<div class="card">
			<h1>{item.work_title}</h1>
			<p class="muted">{t('web.reader.unsupported')}</p>
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, or an in-app path -->
			<a class="btn secondary" href={backHref}>{t('web.reader.backToBook')}</a>
		</div>
	{:else}
		<div class="card">
			<h1>{item.work_title}</h1>
			<p class="muted">{t('web.reader.audiobook')}</p>
			<button class="btn" onclick={() => item && openAudio(item.id, { autoplay: true })}>
				{t('common.listen')}
			</button>
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, or an in-app path -->
			<a class="btn secondary" href={backHref}>{t('web.reader.backToBook')}</a>
		</div>
	{/if}
{/if}
