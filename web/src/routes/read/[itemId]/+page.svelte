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
	import {
		getSeries,
		type ComicPage,
		type ComicWorkDetail,
		type SeriesDetail
	} from '../../../lib/api/comics';
	import { errorMessage } from '../../../lib/format';
	import { t } from '../../../lib/i18n/index.svelte';
	import { lazy } from '../../../lib/lazy';
	import { openAudio } from '../../../lib/player/player.svelte';
	import { sinceOf } from '../../../lib/continueRow';
	import { openPages } from '../../../lib/reader/pageList';
	import { bookFileHint, readerFor } from '../../../lib/reader/route';
	import { entryLabel, nextWork } from '../../../lib/series';

	// Each reader brings its own engine: only the one that is needed is loaded.
	const readers = {
		ebook: () => import('../../../lib/components/EpubReader.svelte'),
		comic: () => import('../../../lib/components/ComicReader.svelte'),
		pdf: () => import('../../../lib/components/PdfReader.svelte')
	};
	type Reader = {
		[Kind in keyof typeof readers]: {
			kind: Kind;
			View: Awaited<ReturnType<(typeof readers)[Kind]>>['default'];
		};
	}[keyof typeof readers];

	async function loadReader(kind: string): Promise<Reader | null> {
		if (!Object.hasOwn(readers, kind)) return null;
		const wanted = kind as keyof typeof readers;
		const { default: View } = await lazy<{ default: unknown }>(readers[wanted]);
		return { kind: wanted, View } as Reader;
	}

	let code = $state.raw<Reader | null>(null);
	let item = $state<ItemDetail | null>(null);
	let file = $state<FileInfo | null>(null);
	let initial = $state<ProgressInfo | null>(null);
	/** For a comic: its work (reading direction) and series (the next volume). Best effort. */
	let comicWork = $state<ComicWorkDetail | null>(null);
	let series = $state<SeriesDetail | null>(null);
	let listing = $state.raw<Promise<ComicPage[]> | null>(null);
	/** For an ebook: the book may have an audiobook. */
	let withAudio = $state(true);
	/** For ebooks and PDFs: the work's language (dictionary, read aloud). Best effort. */
	let workLanguage = $state<string | null>(null);
	/** Opened from a clipping (`?clipping=<id>`): where in the book. */
	let spot = $state.raw<Spot | null>(null);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let loading = $state(true);
	/** Grows with every "Try again". */
	let attempt = $state(0);
	/** `?look=1`: "Just look" (ADR 0039), nothing is kept. */
	const look = $derived(page.url.searchParams.get('look') === '1');

	$effect(() => {
		void attempt;
		const id = Number(page.params.itemId);
		// `?annotation=<id>`: open at that highlight or bookmark instead of the saved position.
		const wanted = page.url.searchParams.get('annotation');
		const clip = page.url.searchParams.get('clipping');
		// `?at=<locator>`: the place of a looked-up word (ADR 0039).
		const at = spotAt(page.url.searchParams.get('at'));
		// `?since=<seconds>`: a place from before that is of an earlier reading (the "Next" of Continue).
		const since = sinceOf(page.url.searchParams.get('since'));
		let current = true;
		item = null;
		file = null;
		initial = null;
		comicWork = null;
		series = null;
		listing = null;
		withAudio = true;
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
					// Without the place nothing opens: a page turned at the start would be saved over it.
					getProgress(id),
					wanted ? listAnnotations(id).catch(() => []) : Promise.resolve([]),
					// A link to a clipping that is gone opens the book where it was left.
					clip ? getClipping(clip).catch(() => null) : Promise.resolve(null)
				]);
				const mark = marks.find((a) => a.id === wanted);
				const progress = mark
					? ({ ...saved, item_id: id, locator: mark.locator } as ProgressInfo)
					: saved;
				if (!current) return;
				const reader = readerFor(detail.kind);
				// Beside what is still asked for; a failure is reported below, or by the reader.
				const arriving = loadReader(reader);
				arriving.catch(() => {});
				const pages = reader === 'comic' ? openPages(id) : null;
				pages?.catch(() => {});
				let loadedWork: ComicWorkDetail | null = null;
				let language: string | null = null;
				if (reader === 'ebook' || reader === 'pdf') {
					// Only a reader-2 server has something that needs it.
					if (untrack(() => reader2Supported(session.info))) {
						const work = await getWork(detail.work_id).catch(() => null);
						if (!current) return;
						language = work?.language ?? null;
						if (work) withAudio = work.items.some((i) => i.kind === 'audio');
					}
				}
				if (reader === 'comic') {
					loadedWork = await getWork(detail.work_id).catch(() => null);
					if (!current) return;
					if (loadedWork?.series) {
						// For the next volume, which can come later; but it may know how the pages are turned.
						const asked = getSeries(loadedWork.series.id).then(
							(found) => {
								if (current) series = found;
							},
							() => {}
						);
						if (!loadedWork.reading_direction) await asked;
						if (!current) return;
					}
				}
				const loaded = await arriving;
				if (!current) return;
				code = loaded;
				item = detail;
				file = files.find((f) => !f.missing) ?? null;
				initial = since > 0 && progress && progress.updated_at <= since ? null : progress;
				spot = linked && linked.item_id === id ? spotOf(linked) : at;
				if (reader === 'audio' && spot?.position != null)
					void openAudio(id, { autoplay: true, moment: { at: spot.position, span: spot.span } });
				else if (reader === 'audio' && untrack(() => look))
					void openAudio(id, { autoplay: true, look: true });
				comicWork = loadedWork;
				listing = pages;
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
	<p class="alert" role="alert">
		{error}
		<button class="btn small" type="button" onclick={() => (attempt += 1)}>
			{t('common.retry')}
		</button>
	</p>
{:else if item && !file}
	<div class="card">
		<h1>{item.work_title}</h1>
		<p class="muted">{t('web.reader.fileGone')}</p>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, or an in-app path -->
		<a class="btn" href={backHref}>{t('web.reader.backToBook')}</a>
	</div>
{:else if item && file}
	{#if code?.kind === 'ebook'}
		<!-- EPUB, and MOBI/AZW3/FB2 (ADR 0012): foliate-js opens them all -->
		{#key `${item.id}:${look}`}
			<code.View
				itemId={item.id}
				fileUrl={fileContentUrl(file.id)}
				fileHint={bookFileHint(item.kind, file.path)}
				title={item.work_title}
				{backHref}
				{initial}
				workId={item.work_id}
				{workLanguage}
				{withAudio}
				{spot}
				{look}
				fromListening={page.url.searchParams.has('instep')}
			/>
		{/key}
	{:else if code?.kind === 'comic'}
		{#key `${item.id}:${look}`}
			<code.View
				itemId={item.id}
				title={item.work_title}
				{backHref}
				{initial}
				workId={item.work_id}
				{listing}
				seriesId={series?.id ?? comicWork?.series?.id ?? null}
				direction={comicWork?.reading_direction ?? series?.reading_direction ?? null}
				next={upcoming}
				{seriesHref}
				{spot}
				{look}
			/>
		{/key}
	{:else if code?.kind === 'pdf'}
		{#key `${item.id}:${look}`}
			<code.View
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
