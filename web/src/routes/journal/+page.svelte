<script lang="ts">
	// The Journal (ADR 0023): the stats of a year, what I am reading, and every finished or
	// abandoned read by month with my review. `?read=<id>` lands on one entry (`&edit=1` with the
	// editor open), `?book=<work id>` on a book that has no read yet.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onDestroy, tick, untrack } from 'svelte';
	import {
		createPastReadReview,
		getJournal,
		journalExportUrl,
		listWorkClippings,
		type ClippingPreview,
		type ClippedBook,
		type JournalEntry,
		type JournalWork,
		type UnreadReview
	} from '../../lib/api/journal';
	import {
		deleteMyReview,
		getMyReview,
		listMyReadsOfWork,
		putMyReview,
		updateRead,
		type ReadInfo,
		type ReviewInfo
	} from '../../lib/api/reviews';
	import { getRecommendations, type SimilarBook } from '../../lib/api/similar';
	import { getWork } from '../../lib/api/works';
	import { reviewWrite } from '../../lib/bookPage';
	import { abandonedLine, finishPatch, pastRead, type FinishForm } from '../../lib/journal/finish';
	import { reviewState, sameReview, type ReviewState } from '../../lib/journal/drafts';
	import { draftOf, setDraft } from '../../lib/journal/drafts.svelte';
	import BookRow from '../../lib/components/BookRow.svelte';
	import EntryCard from '../../lib/components/journal/EntryCard.svelte';
	import Lazy from '../../lib/components/Lazy.svelte';
	import Menu from '../../lib/components/Menu.svelte';
	import type { Written } from '../../lib/components/journal/ReviewEditor.svelte';
	import StatsStrip from '../../lib/components/journal/StatsStrip.svelte';
	import { session } from '../../lib/session.svelte';
	import { errorMessage } from '../../lib/format';
	import { releasePdfPages } from '../../lib/journal/pdfPage';
	import { dateOfTimestamp, formatDate } from '../../lib/dates';
	import { STATUS_LABELS, yearChoices } from '../../lib/history';
	import { t } from '../../lib/i18n/index.svelte';
	import {
		EARLIER,
		groupByMonth,
		monthTitle,
		reviewReadId,
		withReview,
		withUnreadReview
	} from '../../lib/journal/timeline';
	import { loadBookRow } from '../../lib/similar';
	import { journalHref, parseJournalUrl, type JournalParams } from '../../lib/journal/url';

	// The pictures of the previews are only for this view.
	onDestroy(releasePdfPages);

	const PAGE_SIZE = 50;
	const SEARCH_DELAY_MS = 300;

	const params = $derived(parseJournalUrl(page.url.searchParams));

	/** The Journal's menu: the words (ADR 0039) and the export. */
	const moreSections = $derived([
		{
			id: 'more',
			items: [
				...(session.info?.features?.words
					? [{ id: 'words', label: t('common.words'), href: resolve('/journal/words') }]
					: []),
				{
					id: 'export',
					label: t('common.export'),
					href: journalExportUrl(params.year),
					download: true
				},
				...(session.info?.features?.import
					? [{ id: 'import', label: t('common.imports.menu') }]
					: [])
			]
		}
	]);
	// The link alone, so that another change of the address (opening the charts) does not land again.
	const linkedRead = $derived(params.read);
	const linkedBook = $derived(params.book);
	const linkedEdit = $derived(params.edit);
	/** What the server filters by: another value means another list. */
	const filterKey = $derived(JSON.stringify([params.year, params.status, params.review, params.q]));
	const filtered = $derived(
		params.year !== null || params.status !== null || params.review || params.q !== ''
	);

	let items = $state<JournalEntry[]>([]);
	/** Books with clippings and no read: in the timeline, without a status. */
	let clipped = $state<ClippedBook[]>([]);
	let firstOffset = $state(0);
	let total = $state(0);
	let readingNow = $state<JournalEntry[]>([]);
	let unread = $state<UnreadReview[]>([]);
	let years = $state<number[]>([]);
	let loading = $state(true);
	let loadingMore = $state(false);
	/** The import dialog is open. */
	let importing = $state(false);
	let error = $state<string | null>(null);
	let generation = 0;
	/** Counted again after a review is saved. */
	let version = $state(0);

	/** `read:<id>`, `book:<work id>` or `past:<work id>`: the entry whose editor is open. */
	let editing = $state<string | null>(null);
	/** The saved review when the editor was opened (or last refused a save), to see other tabs. */
	let known: ReviewState | null = null;
	/** The review changed somewhere else: what it says now. */
	let elsewhere = $state.raw<ReviewState | null>(null);
	let busy = $state(false);
	let saveError = $state<string | null>(null);
	/** A book a link asks to review that has no read: its own card at the top. */
	let fresh = $state<{
		work: JournalWork;
		review: ReviewInfo | null;
		clippings: number;
		previews: ClippingPreview[];
	} | null>(null);
	/** A linked book with no read that no loaded row shows. */
	let linked = $state<ClippedBook | null>(null);

	/** "For you" (ADR 0027): asked for once, after the Journal itself is there. */
	let forYou = $state.raw<SimilarBook[]>([]);
	let shown = $state(false);
	$effect(() => {
		if (!shown) return;
		return loadBookRow(getRecommendations, (found) => (forYou = found));
	});

	let searchText = $state(untrack(() => params.q));
	let searchInput: HTMLInputElement | undefined = $state();
	let debounce: ReturnType<typeof setTimeout> | undefined;

	/** Reads and clipped books in one list, in the server's order. */
	const rows = $derived<(JournalEntry | ClippedBook)[]>(
		[...items, ...clipped].sort((a, b) => a.position - b.position)
	);
	const groups = $derived(groupByMonth(rows));
	const hasEarlier = $derived(groups.some((g) => g.key === EARLIER));
	const atEnd = $derived(firstOffset + rows.length >= total);
	/** A linked review with no read: at the top, however long the Journal is. */
	const pinned = $derived(fresh ? null : (unread.find((u) => u.work.id === params.book) ?? null));
	/** Its card at the top, until a row of the list has the book. */
	const extra = $derived(
		linked &&
			!loading &&
			!rows.some((r) => r.work.id === linked?.work.id) &&
			!unread.some((u) => u.work.id === linked?.work.id)
			? linked
			: null
	);
	/** Reviews with no read, without the one that has its own card at the top. */
	const loose = $derived(
		unread.filter((u) => u.work.id !== fresh?.work.id && u.work.id !== pinned?.work.id)
	);
	const stripYear = $derived(params.year ?? new Date().getFullYear());
	const empty = $derived(
		rows.length === 0 &&
			readingNow.length === 0 &&
			loose.length === 0 &&
			pinned === null &&
			extra === null &&
			fresh === null
	);

	function query(offset: number, limit: number, read: number | null) {
		return getJournal({
			year: params.year ?? undefined,
			status: params.status ?? undefined,
			hasReview: params.review,
			q: params.q,
			limit,
			offset,
			read: read ?? undefined
		});
	}

	async function load(read: number | null) {
		const mine = ++generation;
		loading = true;
		error = null;
		try {
			const result = await query(0, PAGE_SIZE, read).catch((e) => {
				// A link to a read that is gone: show the Journal, not an error.
				if (read === null) throw e;
				return query(0, PAGE_SIZE, null);
			});
			if (mine !== generation) return;
			items = result.items;
			clipped = result.clipped;
			firstOffset = result.offset;
			total = result.total;
			readingNow = result.reading_now;
			unread = result.reviews_without_read;
			years = result.years;
			loading = false;
			shown = true;
			await land();
		} catch (e) {
			if (mine !== generation) return;
			error = errorMessage(e);
			loading = false;
		}
	}

	async function more() {
		if (loadingMore || atEnd) return;
		const mine = generation;
		loadingMore = true;
		try {
			const result = await query(firstOffset + rows.length, PAGE_SIZE, null);
			if (mine === generation) {
				items = [...items, ...result.items];
				clipped = [...clipped, ...result.clipped];
				total = result.total;
			}
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loadingMore = false;
		}
	}

	async function newer() {
		if (loadingMore || firstOffset === 0) return;
		const mine = generation;
		loadingMore = true;
		const offset = Math.max(0, firstOffset - PAGE_SIZE);
		try {
			const result = await query(offset, firstOffset - offset, null);
			if (mine === generation) {
				items = [...result.items, ...items];
				clipped = [...result.clipped, ...clipped];
				firstOffset = offset;
				total = result.total;
			}
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loadingMore = false;
		}
	}

	/** The element a link means. */
	function targetId(p: JournalParams): string | null {
		if (p.read !== null) return `read-${p.read}`;
		return p.book !== null ? `book-${p.book}` : null;
	}

	/** Show the editor `key` of a book, with the review as the server has it now. */
	function show(key: string, workId: number, saved: ReviewState | null) {
		const draft = draftOf(workId);
		known = saved;
		elsewhere =
			draft && !sameReview(draft.base, saved) ? (saved ?? { rating: null, body: '' }) : null;
		saveError = null;
		editing = key;
	}

	/**
	 * Open the editor of a read. The book's review is fetched first: it may be on another of its
	 * reads, or have changed in another tab, and the editor must never start empty and overwrite it.
	 */
	async function editRead(entry: JournalEntry) {
		try {
			const review = await getMyReview(entry.work.id);
			items = withReview(items, entry.work.id, entry.read.id, review);
			readingNow = withReview(readingNow, entry.work.id, entry.read.id, review);
			show(`read:${entry.read.id}`, entry.work.id, reviewState(review));
		} catch (e) {
			error = errorMessage(e);
		}
	}

	/** Open the editor of a review with no read (`past`: also asking when it was read). */
	async function editLoose(u: { work: JournalWork }, past: boolean) {
		try {
			const review = await getMyReview(u.work.id);
			if (review) {
				unread = withUnreadReview(unread, u.work.id, review);
				clipped = withClippedReview(u.work.id, review);
			}
			show(`${past ? 'past' : 'book'}:${u.work.id}`, u.work.id, reviewState(review));
		} catch (e) {
			error = errorMessage(e);
		}
	}

	/** The review of a book with no read, on its card outside the list. */
	function updateLinked(workId: number, review: ReviewInfo | null) {
		if (linked?.work.id === workId) linked = { ...linked, review, has_review: review !== null };
	}

	/** The review of a clipped book after it changed. */
	function withClippedReview(workId: number, review: ReviewInfo | null): ClippedBook[] {
		updateLinked(workId, review);
		return clipped.map((c) =>
			c.work.id === workId ? { ...c, review, has_review: review !== null } : c
		);
	}

	/** Open the editor the link asks for and scroll to its entry. */
	async function land() {
		const p = params;
		const linked = [...items, ...readingNow].find((e) => e.read.id === p.read);
		if (p.edit && linked) await editRead(linked);
		if (p.edit && p.book !== null && fresh?.work.id === p.book)
			show(`book:${p.book}`, p.book, reviewState(fresh.review));
		const id = targetId(p);
		if (!id) return;
		await tick();
		document.getElementById(id)?.scrollIntoView({ block: 'center' });
	}

	$effect(() => {
		void filterKey;
		untrack(() => {
			if (searchInput !== document.activeElement && searchText.trim() !== params.q)
				searchText = params.q;
			editing = null;
			void load(params.read);
		});
	});

	// Another link while the page is open (the same filters).
	$effect(() => {
		const read = linkedRead;
		const edit = linkedEdit;
		untrack(() => {
			if (read === null || loading) return;
			const here = [...items, ...readingNow].some((e) => e.read.id === read);
			if (here) void land();
			else if (edit) void load(read);
		});
	});

	// "Write a review" or "see my review" of a book: to its read, or to its own card.
	$effect(() => {
		const book = linkedBook;
		const edit = linkedEdit;
		let current = true;
		untrack(() => {
			fresh = null;
			if (linked?.work.id !== book) linked = null;
		});
		if (book === null) return;
		(async () => {
			try {
				const reads = await listMyReadsOfWork(book);
				if (!current) return;
				const read = reviewReadId(reads);
				if (read !== null) {
					replace({ ...params, book: null, read });
					return;
				}
				const [work, review, clips] = await Promise.all([
					getWork(book),
					getMyReview(book),
					listWorkClippings(book, { limit: 3 })
				]);
				if (!current) return;
				const summary = {
					id: work.id,
					title: work.title,
					authors: work.authors,
					cover_url: work.cover_url
				};
				const previews = clips.items.map((c) => ({ ...c, text: c.quote }));
				if (!edit) {
					if (!review && clips.total === 0) return;
					linked = {
						work: summary,
						review,
						has_review: review !== null,
						clippings: clips.total,
						clipping_previews: previews,
						clipped_at: previews[0]?.created_at ?? 0,
						date: previews[0] ? dateOfTimestamp(previews[0].created_at) : '',
						position: -1
					};
					await tick();
					document.getElementById(`book-${book}`)?.scrollIntoView({ block: 'center' });
					return;
				}
				linked = null;
				fresh = { work: summary, review, clippings: clips.total, previews };
				show(`book:${book}`, book, reviewState(review));
				await tick();
				document.getElementById(`book-${book}`)?.scrollIntoView({ block: 'center' });
			} catch (e) {
				if (current) error = errorMessage(e);
			}
		})();
		return () => {
			current = false;
		};
	});

	function replace(next: JournalParams) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(journalHref(next), { replace: true, reset: false });
	}

	/** Filters drop the link: they are about the whole list. */
	function filterBy(patch: Partial<JournalParams>) {
		replace({ ...params, read: null, book: null, edit: false, ...patch });
	}

	function onSearch() {
		clearTimeout(debounce);
		debounce = setTimeout(() => filterBy({ q: searchText }), SEARCH_DELAY_MS);
	}

	/** `discard`: the draft goes too (saved, or the user said so). */
	function closeEditor(discard: number | null = null) {
		editing = null;
		saveError = null;
		elsewhere = null;
		if (discard !== null) setDraft(discard, null);
		// The editor is closed: a reload must not open it again.
		if (params.edit) replace({ ...params, edit: false });
	}

	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		saveError = null;
		try {
			await action();
			version += 1;
		} catch (e) {
			saveError = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	/**
	 * Was the review changed since the editor read it? Then say so and save nothing: saving again
	 * replaces what is there now.
	 */
	async function changedElsewhere(current: ReviewState | null): Promise<boolean> {
		if (sameReview(current, known)) return false;
		known = current;
		elsewhere = current ?? { rating: null, body: '' };
		return true;
	}

	/** Send the review as `written`, and show it. `carrier` is the read it is shown on. */
	function saveReview(workId: number, carrier: number, written: Written) {
		return run(async () => {
			const current = await getMyReview(workId);
			if (await changedElsewhere(reviewState(current))) return;
			const write = reviewWrite(current, written.rating, written.body);
			let review = current;
			if (write?.kind === 'delete') {
				await deleteMyReview(workId);
				review = null;
			} else if (write) {
				review = await putMyReview(workId, write.body);
			}
			items = withReview(items, workId, carrier, review);
			readingNow = withReview(readingNow, workId, carrier, review);
			unread = withUnreadReview(unread, workId, review);
			clipped = withClippedReview(workId, review);
			closeEditor(workId);
		});
	}

	/** "When did you read it?": the read and the review together. */
	function savePastRead(workId: number, written: Written) {
		return run(async () => {
			if (await changedElsewhere(reviewState(await getMyReview(workId)))) return;
			const made = await createPastReadReview(workId, {
				rating_half_stars: written.rating,
				body: written.body,
				year: written.when?.year,
				month: written.when?.month
			});
			closeEditor(workId);
			fresh = null;
			const next = { ...params, book: null, read: made.read.id, edit: false };
			// Drop the filters that would hide the new entry.
			replace({ ...next, year: null, status: null, review: false, q: '' });
			if (!filtered) await load(made.read.id);
		});
	}

	/**
	 * The dates of a read, or of the read a review never had ("I read this before"). The Journal is
	 * then read again at that read, so that its card is in view in its month.
	 */
	async function saveFinish(workId: number, read: ReadInfo | null, form: FinishForm) {
		const status = read?.status === 'abandoned' ? 'abandoned' : 'finished';
		let id = read?.id ?? null;
		if (id !== null) {
			await updateRead(id, finishPatch(form, status));
		} else {
			// The review as it is now goes with the new read: it must not be replaced.
			const review = await getMyReview(workId);
			const { when, then } = pastRead(form);
			const made = await createPastReadReview(workId, {
				rating_half_stars: review?.rating_half_stars,
				body: review?.body ?? '',
				...when
			});
			id = made.read.id;
			if (then) await updateRead(id, then);
		}
		version += 1;
		fresh = null;
		linked = null;
		// Filters that would hide the card are dropped.
		const year = form.mode === 'unknown' ? null : Number(pastRead(form).when.year);
		const keepYear = params.year === null || params.year === year;
		const next = { ...params, book: null, edit: false, read: id };
		if (keepYear && (params.status ?? status) === status && params.q === '') {
			replace(next);
			await load(id);
		} else {
			replace({ ...next, year: null, status: null, review: false, q: '' });
		}
	}

	/** Is a clipped book's first review being written, with when it was read? */
	const asking = (u: UnreadReview) => editing === `past:${u.work.id}`;

	function meta(entry: JournalEntry, reading: boolean): string[] {
		const out: string[] = [];
		// A finished or abandoned read has its own line with the dates.
		if (reading) {
			const started = formatDate(entry.read.started_on);
			if (started) out.push(t('common.startedOn', { date: started }));
		} else if (entry.read.status === 'abandoned' && abandonedLine(entry.read) === null) {
			out.push(t(STATUS_LABELS.abandoned));
		}
		const format = entry.read.format_hint;
		if (format === 'audiobook') out.push(t('common.audiobook'));
		else if (format === 'ebook') out.push(t('common.ebook'));
		return out;
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('web.nav.journal') })}</title>
</svelte:head>

<h1>{t('web.nav.journal')}</h1>

<StatsStrip
	year={stripYear}
	expanded={params.stats}
	{version}
	ontoggle={() => replace({ ...params, stats: !params.stats })}
/>

<form class="toolbar" role="search" onsubmit={(e) => e.preventDefault()}>
	<label class="visually-hidden" for="journal-search">{t('web.journal.searchLabel')}</label>
	<input
		id="journal-search"
		type="search"
		autocomplete="off"
		placeholder={t('web.journal.searchPlaceholder')}
		bind:this={searchInput}
		bind:value={searchText}
		oninput={onSearch}
	/>
	<label class="visually-hidden" for="journal-year">{t('common.year')}</label>
	<select
		id="journal-year"
		value={params.year ?? ''}
		onchange={(e) =>
			filterBy({ year: e.currentTarget.value === '' ? null : Number(e.currentTarget.value) })}
	>
		<option value="">{t('web.history.allYears')}</option>
		{#each yearChoices(years, params.year ?? new Date().getFullYear()) as y (y)}
			<option value={y}>{y}</option>
		{/each}
	</select>
	<label class="visually-hidden" for="journal-status">{t('common.status')}</label>
	<select
		id="journal-status"
		value={params.status ?? ''}
		onchange={(e) => {
			const v = e.currentTarget.value;
			filterBy({ status: v === 'finished' || v === 'abandoned' ? v : null });
		}}
	>
		<option value="">{t('web.journal.anyStatus')}</option>
		<option value="finished">{t('common.finished')}</option>
		<option value="abandoned">{t('common.abandoned')}</option>
	</select>
	<label class="check">
		<input
			type="checkbox"
			checked={params.review}
			onchange={(e) => filterBy({ review: e.currentTarget.checked })}
		/>
		{t('web.journal.withReview')}
	</label>
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an API download -->
	<div class="more">
		<Menu
			label={t('common.moreActions')}
			sections={moreSections}
			end
			onselect={(id) => {
				if (id === 'import') importing = true;
			}}
		>
			{#snippet icon()}<span aria-hidden="true">⋯</span>{/snippet}
		</Menu>
	</div>
</form>

{#if importing}
	<Lazy
		load={() => import('../../lib/components/journal/ImportDialog.svelte')}
		props={{
			onclose: () => (importing = false),
			onchanged: () => {
				version += 1;
				void load(null);
			}
		}}
	/>
{/if}

{#if error}<p class="alert" role="alert">{error}</p>{/if}

{#snippet freshCard({ work, review, clippings, previews }: NonNullable<typeof fresh>)}
	<div class="fresh">
		<EntryCard
			id="book-{work.id}"
			{work}
			meta={[]}
			{review}
			hasReview={review !== null}
			{clippings}
			{previews}
			finish={review ? null : undefined}
			onfinish={(form) => saveFinish(work.id, null, form)}
			target
			editing={editing === `book:${work.id}`}
			askWhen
			{busy}
			error={saveError}
			draft={draftOf(work.id)}
			{elsewhere}
			ondraft={(d) => setDraft(work.id, d)}
			ondiscard={() => setDraft(work.id, null)}
			onedit={() => show(`book:${work.id}`, work.id, reviewState(review))}
			onsave={(written) => void savePastRead(work.id, written)}
			oncancel={() => closeEditor(work.id)}
		/>
	</div>
{/snippet}

{#if fresh}{@render freshCard(fresh)}{/if}

{#if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if empty && !error}
	<div class="card empty">
		{#if filtered}
			<h2>{t('web.journal.noMatches')}</h2>
			<button
				class="btn secondary"
				type="button"
				onclick={() => replace(parseJournalUrl(new URLSearchParams()))}
			>
				{t('common.clearFilter')}
			</button>
		{:else}
			<h2>{t('web.history.nothing')}</h2>
			<p class="muted">{t('web.journal.nothingBody')}</p>
			<a class="btn" href={resolve('/')}>{t('common.goToLibrary')}</a>
		{/if}
	</div>
{:else}
	{#snippet card(entry: JournalEntry, reading: boolean)}
		<EntryCard
			id="read-{entry.read.id}"
			work={entry.work}
			meta={meta(entry, reading)}
			finish={reading ? undefined : entry.read}
			onfinish={(form) => saveFinish(entry.work.id, entry.read, form)}
			review={entry.review ?? null}
			hasReview={entry.has_review}
			clippings={entry.clippings}
			previews={entry.clipping_previews}
			matched={entry.matched_clipping}
			percent={reading ? (entry.progress?.percent ?? null) : null}
			target={params.read === entry.read.id}
			editing={editing === `read:${entry.read.id}`}
			{busy}
			error={saveError}
			draft={draftOf(entry.work.id)}
			{elsewhere}
			ondraft={(d) => setDraft(entry.work.id, d)}
			ondiscard={() => setDraft(entry.work.id, null)}
			onedit={() => void editRead(entry)}
			onsave={(written) => void saveReview(entry.work.id, entry.read.id, written)}
			oncancel={() => closeEditor(entry.work.id)}
			ondelete={() =>
				void saveReview(entry.work.id, entry.read.id, { rating: null, body: '', when: null })}
		/>
	{/snippet}

	{#snippet looseCard(u: UnreadReview)}
		<EntryCard
			id="book-{u.work.id}"
			work={u.work}
			meta={[]}
			review={u.review}
			hasReview
			clippings={u.clippings}
			previews={u.clipping_previews}
			matched={u.matched_clipping}
			target={params.book === u.work.id}
			editing={editing === `book:${u.work.id}` || asking(u)}
			askWhen={asking(u)}
			{busy}
			error={saveError}
			draft={draftOf(u.work.id)}
			{elsewhere}
			ondraft={(d) => setDraft(u.work.id, d)}
			ondiscard={() => setDraft(u.work.id, null)}
			onedit={() => void editLoose(u, false)}
			finish={u.work.gone ? undefined : null}
			onfinish={(form) => saveFinish(u.work.id, null, form)}
			onsave={(written) => {
				if (asking(u)) void savePastRead(u.work.id, written);
				else void saveReview(u.work.id, 0, written);
			}}
			oncancel={() => closeEditor(u.work.id)}
			ondelete={asking(u)
				? undefined
				: () => void saveReview(u.work.id, 0, { rating: null, body: '', when: null })}
		/>
	{/snippet}

	{#snippet clippedCard(c: ClippedBook)}
		<EntryCard
			id="book-{c.work.id}"
			work={c.work}
			meta={c.date ? [t('web.journal.clippedOn', { date: formatDate(c.date) })] : []}
			review={c.review ?? null}
			hasReview={c.has_review}
			clippings={c.clippings}
			previews={c.clipping_previews}
			matched={c.matched_clipping}
			target={params.book === c.work.id}
			editing={editing === `book:${c.work.id}` || editing === `past:${c.work.id}`}
			askWhen={editing === `past:${c.work.id}`}
			{busy}
			error={saveError}
			draft={draftOf(c.work.id)}
			{elsewhere}
			ondraft={(d) => setDraft(c.work.id, d)}
			ondiscard={() => setDraft(c.work.id, null)}
			onedit={() => void editLoose(c, c.review == null && !c.work.gone)}
			finish={c.review && !c.work.gone ? null : undefined}
			onfinish={(form) => saveFinish(c.work.id, null, form)}
			onsave={(written) => {
				if (editing === `past:${c.work.id}`) void savePastRead(c.work.id, written);
				else void saveReview(c.work.id, 0, written);
			}}
			oncancel={() => closeEditor(c.work.id)}
			ondelete={editing === `past:${c.work.id}`
				? undefined
				: () => void saveReview(c.work.id, 0, { rating: null, body: '', when: null })}
		/>
	{/snippet}

	{#if pinned}<div class="list">{@render looseCard(pinned)}</div>{/if}
	{#if extra}<div class="list">{@render clippedCard(extra)}</div>{/if}

	{#if readingNow.length > 0}
		<section aria-labelledby="reading-now">
			<h2 id="reading-now">{t('web.journal.readingNow')}</h2>
			<div class="list">
				{#each readingNow as entry (entry.read.id)}
					{@render card(entry, true)}
				{/each}
			</div>
		</section>
	{/if}

	<!-- Not among search results, and not above an entry a link leads to: it comes late and would move it. -->
	{#if !filtered && params.read === null && params.book === null}
		<BookRow id="for-you" heading={t('common.forYou')} items={forYou} />
	{/if}

	{#if firstOffset > 0}
		<p>
			<button class="btn secondary" type="button" disabled={loadingMore} onclick={newer}>
				{t('web.journal.loadNewer')}
			</button>
		</p>
	{/if}

	{#each groups as group (group.key)}
		<section aria-labelledby="m-{group.key}" data-testid="journal-month">
			<h2 id="m-{group.key}">
				{group.key === EARLIER ? t('web.journal.earlier') : monthTitle(group)}
			</h2>
			<div class="list">
				{#each group.entries as row ('read' in row ? `r${row.read.id}` : `c${row.work.id}`)}
					{#if 'read' in row}
						{@render card(row, false)}
					{:else if row.work.id !== fresh?.work.id}
						{@render clippedCard(row)}
					{/if}
				{/each}
				{#if group.key === EARLIER && atEnd}
					{#each loose as u (u.work.id)}
						{@render looseCard(u)}
					{/each}
				{/if}
			</div>
		</section>
	{/each}

	{#if !hasEarlier && atEnd && loose.length > 0}
		<section aria-labelledby="m-earlier">
			<h2 id="m-earlier">{t('web.journal.earlier')}</h2>
			<div class="list">
				{#each loose as u (u.work.id)}
					{@render looseCard(u)}
				{/each}
			</div>
		</section>
	{/if}

	{#if !atEnd}
		<p>
			<button class="btn secondary" type="button" disabled={loadingMore} onclick={more}>
				{loadingMore ? t('common.loading') : t('common.loadMore')}
			</button>
		</p>
	{/if}
{/if}

<style>
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
		margin-bottom: 1.25rem;
	}

	.toolbar input[type='search'] {
		flex: 1 1 12rem;
	}

	.check {
		display: inline-flex;
		gap: 0.4rem;
		align-items: center;
	}

	.more {
		margin-left: auto;
	}

	.fresh {
		margin-bottom: 1.25rem;
	}

	.list {
		display: grid;
		gap: 0.75rem;
		margin-bottom: 1.5rem;
	}

	.empty {
		text-align: center;
		padding: 2.5rem 1rem;
	}
</style>
