<script lang="ts">
	// One book: what it is, one row of buttons, and its description. Everything else is behind
	// those buttons (BookActions).
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { ApiError } from '../../../lib/api/client';
	import { getProgress } from '../../../lib/api/progress';
	import { getWork, listItemFiles, type ItemInfo, type WorkDetail } from '../../../lib/api/works';
	import { organisationOf, sendToEreaderEnabled, type FolderRef } from '../../../lib/api/organise';
	import { reader2Supported } from '../../../lib/api/reader2';
	import type { ComicWorkDetail } from '../../../lib/api/comics';
	import { getSimilarBooks, type SimilarBook } from '../../../lib/api/similar';
	import { formatsOf, primaryFormat, type LoadedItem } from '../../../lib/bookPage';
	import BookActions from '../../../lib/components/BookActions.svelte';
	import BookRow from '../../../lib/components/BookRow.svelte';
	import BookShelves from '../../../lib/components/BookShelves.svelte';
	import BookTerms from '../../../lib/components/BookTerms.svelte';
	import Chips from '../../../lib/components/Chips.svelte';
	import Cover from '../../../lib/components/Cover.svelte';
	import Lazy from '../../../lib/components/Lazy.svelte';
	import SourceCredit from '../../../lib/components/SourceCredit.svelte';
	import { errorMessage, groupCredits, identifiedText, joinNames } from '../../../lib/format';
	import { t } from '../../../lib/i18n/index.svelte';
	import { formatsOfKinds } from '../../../lib/library/filters';
	import { formatName } from '../../../lib/organise/filter';
	import { organisationOn } from '../../../lib/organise/folders.svelte';
	import { formatRange, readingDirectionLabel } from '../../../lib/series';
	import { listenTo } from '../../../lib/player/player.svelte';
	import { session } from '../../../lib/session.svelte';
	import { loadBookRow } from '../../../lib/similar';

	let work = $state<WorkDetail | null>(null);
	let items = $state<LoadedItem[]>([]);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	/** The title of the book that was just put in the trash. */
	let deleted = $state<string | null>(null);
	let loading = $state(true);
	let mine = $state<{ hidden: boolean; folders: FolderRef[] }>({ hidden: false, folders: [] });

	async function loadFiles(item: ItemInfo): Promise<LoadedItem> {
		const asked = getProgress(item.id).catch(() => null);
		try {
			const files = await listItemFiles(item.id);
			return { item, files, error: null, progress: await asked };
		} catch (e) {
			return { item, files: [], error: errorMessage(e), progress: await asked };
		}
	}

	/** Load a work and the files of its items. */
	async function fetchAll(id: number): Promise<{ detail: WorkDetail; loaded: LoadedItem[] }> {
		const detail = await getWork(id);
		return { detail, loaded: await Promise.all(detail.items.map(loadFiles)) };
	}

	function adopt(detail: WorkDetail, loaded: LoadedItem[]) {
		work = detail;
		items = loaded;
		const organised = organisationOf(detail);
		mine = { hidden: organised.hidden, folders: organised.collections };
	}

	$effect(() => {
		const id = Number(page.params.id);
		let current = true;
		work = null;
		items = [];
		error = null;
		notFound = false;
		deleted = null;
		editingTerms = false;
		loading = true;
		if (!Number.isInteger(id) || id < 1) {
			notFound = true;
			loading = false;
			return;
		}
		(async () => {
			try {
				const { detail, loaded } = await fetchAll(id);
				if (current) adopt(detail, loaded);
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

	/** The work changed (an edit, a match, a merge): load it again without the spinner. */
	async function reload() {
		const id = Number(page.params.id);
		try {
			const { detail, loaded } = await fetchAll(id);
			adopt(detail, loaded);
			error = null;
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) notFound = true;
			else error = errorMessage(e);
		}
	}

	// Asked for once the book is on screen, and again only for another book.
	const shownId = $derived(work?.id ?? null);
	let similar = $state.raw<{ id: number; items: SimilarBook[] } | null>(null);
	// Identifying a book changes what it is similar to.
	const shownSource = $derived(work?.source?.url ?? null);
	$effect(() => {
		const id = shownId;
		void shownSource;
		similar = null;
		if (id === null) return;
		return loadBookRow(
			() => getSimilarBooks(id),
			(found) => (similar = { id, items: found })
		);
	});

	const isAdmin = $derived(session.user?.role === 'admin');
	const organise = $derived(organisationOn());
	let editingTerms = $state(false);

	// The fields ADR 0012 adds (volume, chapter, direction, genres, tags, age rating).
	const comic = $derived(work as ComicWorkDetail | null);
	const isComic = $derived((work?.items ?? []).some((i) => (i.kind as string) === 'comic'));
	const groups = $derived(work ? groupCredits(work.authors) : null);
	const byline = $derived(
		groups ? joinNames(groups.authors.length > 0 ? groups.authors : work!.authors) : ''
	);
	/** What the main button opens; the cover opens the same. */
	const primary = $derived(primaryFormat(formatsOf(items)));
	const facts = $derived(
		[
			formatsOfKinds((work?.items ?? []).map((i) => i.kind))
				.map(formatName)
				.join(', '),
			work?.language ?? '',
			work?.published_year ? String(work.published_year) : '',
			isComic ? readingDirectionLabel(comic?.reading_direction ?? 'ltr') : ''
		].filter((f) => f !== '')
	);
</script>

<svelte:head>
	<title>{work ? `${work.title} · moreader` : 'moreader'}</title>
</svelte:head>

<p><a href={resolve('/')}>{t('web.book.backLibrary')}</a></p>

{#if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if deleted !== null}
	<div class="card" role="status">
		<h1>{t('common.movedToTrash', { title: deleted })}</h1>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
		<p><a href="/admin#trash">{t('common.trash')}</a></p>
	</div>
{:else if notFound}
	<div class="card">
		<h1>{t('web.book.notFound')}</h1>
		<p class="muted">{t('web.series.removed')}</p>
	</div>
{:else if error}
	<p class="alert" role="alert">{error}</p>
{:else if work && groups}
	<article class="work">
		<div class="cover">
			{#snippet cover(book: WorkDetail)}
				<Cover
					workId={book.id}
					title={book.title}
					by={byline}
					hasCover={book.cover_url !== null && book.cover_url !== undefined}
					size="full"
					eager
					version={book.updated_at}
				/>
			{/snippet}
			<!-- The same as the main button beside it, so keyboards and screen readers skip this one. -->
			{#if !primary}
				{@render cover(work)}
			{:else if primary.audio}
				<button
					class="open"
					type="button"
					data-testid="cover-open"
					tabindex="-1"
					aria-hidden="true"
					onclick={() => listenTo(primary.item.id)}
				>
					{@render cover(work)}
				</button>
			{:else}
				<a
					class="open"
					href={resolve('/read/[itemId]', { itemId: String(primary.item.id) })}
					data-testid="cover-open"
					tabindex="-1"
					aria-hidden="true"
				>
					{@render cover(work)}
				</a>
			{/if}
			{#if work.can_identify && work.match_state === 'needs_review'}
				<span class="review-badge" data-testid="needs-review">{t('common.needsReview')}</span>
			{/if}
		</div>

		<div class="info">
			<h1>{work.title}</h1>
			{#if work.subtitle}<p class="subtitle">{work.subtitle}</p>{/if}

			{#if groups.authors.length > 0}<p class="credit">{joinNames(groups.authors)}</p>{/if}
			{#if groups.narrators.length > 0}
				<p class="credit muted">
					{t('web.book.narratedBy', { names: joinNames(groups.narrators) })}
				</p>
			{/if}
			{#if groups.translators.length > 0}
				<p class="credit muted">
					{t('web.book.translatedBy', { names: joinNames(groups.translators) })}
				</p>
			{/if}
			{#if work.series || comic?.volume_number != null || comic?.chapter_number != null}
				<p class="credit">
					{#if work.series}
						<a href={resolve('/series/[id]', { id: String(work.series.id) })}>{work.series.name}</a>
						{#if work.series.index !== null && work.series.index !== undefined}
							#{work.series.index}
						{/if}
					{/if}
					{#if comic?.volume_number != null}
						<span class="muted">
							{t('web.book.volume', {
								number: formatRange(comic.volume_number, comic.volume_end)
							})}
						</span>
					{/if}
					{#if comic?.chapter_number != null}
						<span class="muted">
							{t('web.book.chapter', {
								number: formatRange(comic.chapter_number, comic.chapter_end)
							})}
						</span>
					{/if}
				</p>
			{/if}

			<p class="credit muted" data-testid="facts">{facts.join(' · ')}</p>

			<div class="chips">
				<Chips
					items={comic?.age_rating ? [comic.age_rating] : []}
					label={t('web.series.ageRating')}
					tone="accent"
				/>
				{#if mine.hidden}<span class="hidden-badge" data-testid="hidden-badge">
						{t('web.work.hiddenBadge')}
					</span>{/if}
			</div>
			{#if work.identified_at}
				<!-- Only admins are told (ADR 0022). -->
				<p class="credit muted" data-testid="identified-by">
					{identifiedText(work.identified_by, work.identified_at)}
				</p>
			{/if}

			{#key work.id}
				<BookActions
					{work}
					{items}
					admin={isAdmin}
					{organise}
					annotations={reader2Supported(session.info)}
					send={organise && sendToEreaderEnabled(session.info)}
					onchanged={reload}
					onorganised={(hidden) => (mine = { ...mine, hidden })}
					ondeleted={() => {
						deleted = work?.title ?? '';
						work = null;
					}}
				/>
			{/key}

			{#if organise}
				{#key work.id}
					<BookShelves
						workId={work.id}
						title={work.title}
						containing={mine.folders}
						onchanged={(folders) => (mine = { ...mine, folders })}
					/>
				{/key}
			{/if}
			{#key work.id}
				<BookTerms
					genres={comic?.genres ?? []}
					tags={comic?.tags ?? []}
					onedit={work.can_identify ? () => (editingTerms = true) : undefined}
				/>
			{/key}
			{#if editingTerms && work.can_identify}
				<Lazy
					load={() => import('../../../lib/components/TermsDialog.svelte')}
					props={{ work, onchanged: reload, onclose: () => (editingTerms = false) }}
				/>
			{/if}

			{#if work.description}
				<!-- Plain text only: never {@html}. Line breaks come from the CSS. -->
				<p class="description">{work.description}</p>
				<SourceCredit source={work.source} />
			{/if}
		</div>
	</article>

	{#if similar?.id === work.id}
		{#key work.id}
			<BookRow id="similar-books" heading={t('common.similarBooks')} items={similar.items} />
		{/key}
	{/if}
{/if}

<style>
	.work {
		/* The gear sits in its top right corner (BookActions). */
		position: relative;
		display: grid;
		grid-template-columns: minmax(9rem, 16rem) 1fr;
		gap: 1.5rem 2rem;
		margin-bottom: 1.5rem;
		align-items: start;
	}

	@media (max-width: 36rem) {
		.work {
			grid-template-columns: 1fr;
			/* A first line of its own for the gear. */
			padding-top: 3rem;
		}

		.cover {
			max-width: 12rem;
		}
	}

	.cover {
		position: relative;
	}

	.open {
		display: block;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		text-decoration: none;
		cursor: pointer;
	}

	.review-badge {
		/* A tap on it is a tap on the cover. */
		pointer-events: none;
		position: absolute;
		top: var(--space-2);
		left: var(--space-2);
		padding: 0.1rem 0.6rem;
		border: 1px solid var(--warning);
		border-radius: var(--radius-pill);
		background: var(--surface-raised);
		color: var(--warning);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
	}

	.info {
		min-width: 0;
	}

	@media (min-width: 36.01rem) {
		.info h1 {
			padding-right: 3.5rem;
		}
	}

	h1 {
		margin-bottom: 0.25rem;
		overflow-wrap: anywhere;
	}

	.subtitle {
		margin: 0 0 0.5rem;
		font-size: 1.1rem;
		color: var(--muted);
	}

	.credit {
		margin: 0;
		overflow-wrap: anywhere;
	}

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		align-items: center;
		margin-top: var(--space-2);
	}

	.chips :global(ul) {
		margin: 0;
	}

	.hidden-badge {
		padding: 0 0.5rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		color: var(--muted);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		text-transform: uppercase;
	}

	.description {
		white-space: pre-line;
		max-width: 65ch;
		overflow-wrap: anywhere;
	}
</style>
