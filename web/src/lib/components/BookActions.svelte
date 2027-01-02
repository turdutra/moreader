<script lang="ts">
	// The one row of buttons of a book page (Read or Listen, Download, the stars and Status), the
	// gear in the page's top right corner, one line about my review under it (it lives in the Journal, ADR 0023), and the dialogs
	// they open.
	import { followsVoice, getAlignment } from '../api/follow';
	import { getInStep, inStepSupported, type InStep } from '../api/inStep';
	import { LISTEN_FROM_READING, inStepSection } from '../inStep/menu';
	import { session } from '../session.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { getWorkMatch, matchWork } from '../api/metadata';
	import { retryQuarantined, type QuarantinedFile } from '../api/admin';
	import { canSend, hideWorks, organisationOf, unhideWork } from '../api/organise';
	import {
		createRead,
		deleteMyReview,
		getMyReview,
		listMyReadsOfWork,
		putMyReview,
		updateRead,
		type ReadInfo,
		type ReadStatus,
		type ReviewInfo
	} from '../api/reviews';
	import { fileContentUrl, type WorkDetail } from '../api/works';
	import {
		currentStatus,
		downloadSections,
		formatSections,
		formatsOf,
		gearSections,
		mainFormats,
		primaryFormat,
		primaryLabel,
		reviewWrite,
		starPick,
		statusChange,
		statusLabel,
		statusSections,
		type Format,
		type LoadedItem
	} from '../bookPage';
	import { todayLocal } from '../dates';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { matchResultText } from '../metadata';
	import { reviewState, sameReview } from '../journal/drafts';
	import { draftOf, setDraft } from '../journal/drafts.svelte';
	import { hasText, reviewReadId } from '../journal/timeline';
	import { clippingsHref, journalHref } from '../journal/url';
	import { listWorkClippings } from '../api/journal';
	import { closePlayer, listenTo, openAudio, player } from '../player/player.svelte';
	import { visiting } from '../reader/visit.svelte';
	import { readError } from '../reads';
	import { starsText } from '../rating';
	import GearIcon from './GearIcon.svelte';
	import HeadphonesIcon from './HeadphonesIcon.svelte';
	import Lazy from './Lazy.svelte';
	import Menu from './Menu.svelte';
	import ReviewDialog from './ReviewDialog.svelte';
	import StarRating from './StarRating.svelte';
	import Stars from './Stars.svelte';

	interface Props {
		work: WorkDetail;
		items: LoadedItem[];
		admin: boolean;
		/** The server has folders and hiding. */
		organise: boolean;
		/** The server has highlights and notes. */
		annotations: boolean;
		/** The server can mail to e-readers. */
		send: boolean;
		/** The work changed on the server: load it and its files again. */
		onchanged: () => Promise<void>;
		/** Hidden changed: what the page shows about it. */
		onorganised?: (hidden: boolean) => void;
		/** The whole book was put in the trash. */
		ondeleted?: () => void;
	}

	let {
		work,
		items,
		admin,
		organise,
		annotations,
		send,
		onchanged,
		onorganised,
		ondeleted
	}: Props = $props();

	type Dialog =
		| 'review'
		| 'history'
		| 'send'
		| 'notes'
		| 'details'
		| 'identify'
		| 'edit'
		| 'split'
		| 'merge'
		| 'follow'
		| 'delete';
	let dialog = $state<Dialog | null>(null);
	const close = () => (dialog = null);

	let review = $state<ReviewInfo | null>(null);
	let reads = $state<ReadInfo[] | null>(null);
	let quarantined = $state<QuarantinedFile[]>([]);
	let hidden = $state(untrack(() => organisationOf(work).hidden));

	let busy = $state(false);
	let error = $state<string | null>(null);
	let note = $state<{ text: string; workId?: number } | null>(null);
	let clearing = $state(false);

	// A reload of the work (an edit, a merge) brings fresh values.
	$effect(() => {
		const fresh = organisationOf(work);
		untrack(() => (hidden = fresh.hidden));
	});

	async function loadMine() {
		try {
			[review, reads] = await Promise.all([getMyReview(work.id), listMyReadsOfWork(work.id)]);
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function loadQuarantined() {
		if (!admin) return;
		// Only for the gear's "retry" entry: a failure just leaves it out.
		quarantined = (await getWorkMatch(work.id).catch(() => null))?.quarantined ?? [];
	}

	/** For the line to the book's clippings (ADR 0023); a failure just leaves it out. */
	let clippings = $state(0);

	/** The gear offers "Follow the voice…" unless nothing can be done for this book. */
	let followVoice = $state(false);

	onMount(() => {
		if (untrack(() => admin && bothFormats && followsVoice(session.info)))
			getAlignment(untrack(() => work.id)).then(
				(found) => (followVoice = found?.possible === true),
				() => {}
			);
		listWorkClippings(
			untrack(() => work.id),
			{ limit: 1 }
		).then(
			(page) => (clippings = page.total),
			() => {}
		);
		void loadMine();
		void loadQuarantined();
		// Without a place in either format there is none to go to.
		if (
			untrack(() => bothFormats && items.some((i) => i.progress) && inStepSupported(session.info))
		)
			getInStep(untrack(() => work.id)).then(
				(found) => (map = found),
				() => {}
			);
	});

	// --- Read / Listen ---

	const readHref = (itemId: number) => resolve('/read/[itemId]', { itemId: String(itemId) });
	const formats = $derived(formatsOf(items));
	const primary = $derived(primaryFormat(formats));
	/** To read and to listen: the formats are behind the ▾ of the first. */
	const buttons = $derived(mainFormats(formats));
	/** The one used last stands out. */
	const styleOf = (format: Format) => (format === primary ? 'btn' : 'btn secondary');
	const labelOf = (format: Format) =>
		primaryLabel(
			format,
			{
				itemId: visiting(player.itemId) ? null : player.itemId,
				ready: player.status === 'ready',
				playing: player.playing
			},
			buttons.length > 1
		);

	// The other format's place, when it is worth going to (ADR 0040).
	let map = $state.raw<InStep | null>(null);
	const bothFormats = $derived(
		items.some((i) => i.item.kind === 'epub') && items.some((i) => i.item.kind === 'audio')
	);
	const inStep = $derived(map ? inStepSection(map, items, readHref) : null);
	const readSections = $derived.by(() => {
		const [first, ...rest] = formatSections(formats, readHref, primary);
		return inStep?.section ? [first, inStep.section, ...rest] : [first, ...rest];
	});

	function chooseFormat(id: string) {
		if (id.startsWith('look:')) {
			// The others are links to the reader.
			if (primary?.audio) void openAudio(primary.item.id, { autoplay: true, look: true });
			return;
		}
		if (id === LISTEN_FROM_READING) {
			if (map && inStep?.listenAt != null)
				void openAudio(map.audio_item_id, { autoplay: true, from: inStep.listenAt });
			return;
		}
		if (!id.startsWith('format:')) return;
		const itemId = Number(id.slice('format:'.length));
		// The other formats are links; only the audio ones need code.
		if (formats.find((f) => f.item.id === itemId)?.audio)
			void openAudio(itemId, { autoplay: true });
	}

	// --- Download ---

	const sendable = $derived(
		items.filter((i) => canSend(i.item.kind)).flatMap((i) => i.files.filter((f) => !f.missing))
	);
	const downloads = $derived(
		downloadSections(items, {
			fileHref: (id) => fileContentUrl(id, true),
			send: send && sendable.length > 0
		})
	);

	// --- rating and review ---

	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		error = null;
		note = null;
		try {
			await action();
		} catch (e) {
			error = readError(e);
		} finally {
			busy = false;
		}
	}

	async function writeReview(rating: number | null, body: string) {
		const write = reviewWrite(review, rating, body);
		if (write?.kind === 'delete') {
			await deleteMyReview(work.id);
			review = null;
		} else if (write) {
			review = await putMyReview(work.id, write.body);
		}
	}

	const rating = $derived(review?.rating_half_stars ?? 0);

	function pick(halfStars: number) {
		const what = starPick(rating, halfStars);
		if (what === 'none') return;
		if (what === 'confirm-clear') {
			clearing = true;
			return;
		}
		clearing = false;
		void run(async () => {
			await writeReview(halfStars, review?.body ?? '');
			dialog = 'review';
		});
	}

	function clearRating() {
		void run(async () => {
			await writeReview(null, review?.body ?? '');
			clearing = false;
		});
	}

	function saveReview(body: string) {
		void run(async () => {
			await writeReview(review?.rating_half_stars ?? null, body);
			setDraft(work.id, null);
			dialog = null;
		});
	}

	/** The same draft the Journal keeps. */
	function draftReview(body: string) {
		const saved = reviewState(review);
		const next = { rating: saved?.rating ?? null, body };
		setDraft(work.id, sameReview(next, saved) ? null : { ...next, base: saved });
	}

	/** The Journal entry of this book, with the editor when asked (ADR 0023). */
	function journalLink(edit: boolean): string {
		const read = reviewReadId(reads ?? []);
		return journalHref(read === null ? { book: work.id, edit } : { read, edit });
	}

	function editReview() {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
		void goto(journalLink(true));
	}

	// --- status ---

	const status = $derived(reads ? currentStatus(reads) : (work.my_read_status ?? null));

	async function reloadReads() {
		reads = await listMyReadsOfWork(work.id);
	}

	function chooseStatus(id: string) {
		if (id === 'history') {
			dialog = 'history';
			return;
		}
		const next = id.slice('status:'.length) as ReadStatus;
		void run(async () => {
			await reloadReads();
			const change = statusChange(next, reads ?? [], todayLocal());
			if (!change) return;
			if (change.kind === 'create') await createRead(work.id, change.body);
			else await updateRead(change.id, change.body);
			await reloadReads();
		});
	}

	// --- the gear ---

	const gear = $derived(
		gearSections({
			admin,
			identify: work.can_identify,
			organise,
			annotations,
			hidden,
			hasReview: (review?.body ?? '') !== '',
			formats: items.length,
			deletable: items.some((i) => i.item.deletable),
			quarantined,
			followVoice
		})
	);

	function chooseGear(id: string) {
		error = null;
		note = null;
		if (id === 'hide') {
			void run(async () => {
				if (hidden) await unhideWork(work.id);
				else await hideWorks([work.id]);
				hidden = !hidden;
				onorganised?.(hidden);
				note = {
					text: hidden ? t('web.book.hiddenNow') : t('web.book.backNow')
				};
			});
		} else if (id === 'review') {
			editReview();
		} else if (id === 'rematch') {
			void run(async () => {
				const r = await matchWork(work.id);
				await changed();
				note = { text: matchResultText(r.result, r.message) };
			});
		} else if (id.startsWith('retry:')) {
			const file = quarantined.find((q) => q.id === Number(id.slice('retry:'.length)));
			if (!file) return;
			void run(async () => {
				await retryQuarantined(file.id);
				note = {
					text: t('web.quarantine.retried', { path: file.path, library: file.library })
				};
				await loadQuarantined();
			});
		} else {
			dialog = id as Dialog;
		}
	}

	/** Something changed on the server: the work, and with a merge also my reads and review. */
	async function changed(text?: string) {
		if (text) note = { text };
		await onchanged();
		await Promise.all([loadMine(), loadQuarantined()]);
	}

	function merged(into: number, text: string) {
		if (into === work.id) {
			void changed(text);
			return;
		}
		void goto(resolve('/works/[id]', { id: String(into) }));
	}

	function deleted(itemIds: number[], whole: boolean) {
		dialog = null;
		if (player.itemId !== null && itemIds.includes(player.itemId)) void closePlayer();
		if (whole) ondeleted?.();
		else void changed(t('common.movedToTrash', { title: work.title }));
	}
</script>

<!-- In the top right corner of the page's content (the page leaves it room). -->
<div class="corner" data-testid="book-gear">
	<Menu
		label={t('common.bookMenu')}
		sections={gear}
		onselect={chooseGear}
		buttonClass="btn secondary gear"
		end
	>
		{#snippet icon()}<GearIcon />
		{/snippet}
	</Menu>
</div>

<div class="actions" data-testid="book-actions">
	{#each buttons as format, i (format.audio)}
		<div class="split">
			{#if format.audio}
				<button class={styleOf(format)} type="button" onclick={() => listenTo(format.item.id)}>
					{#if buttons.length > 1}<HeadphonesIcon />{/if}{labelOf(format)}
				</button>
			{:else}
				<a class={styleOf(format)} href={readHref(format.item.id)}>{labelOf(format)}</a>
			{/if}
			{#if i === 0}
				<Menu
					label={formats.length > 1 ? t('common.chooseFormat') : t('common.moreActions')}
					sections={readSections}
					onselect={chooseFormat}
					buttonClass="{styleOf(format)} caret"
				>
					{#snippet icon()}<span aria-hidden="true">▾</span>{/snippet}
				</Menu>
			{/if}
		</div>
	{:else}
		<button class="btn" type="button" disabled>{t('common.missingCapital')}</button>
	{/each}

	<Menu
		label={t('common.download')}
		sections={downloads}
		disabled={downloads.length === 0}
		onselect={(id) => {
			if (id === 'send') dialog = 'send';
		}}
	/>

	<StarRating
		value={rating}
		onpick={pick}
		disabled={busy || reads === null}
		label={t('common.yourRating', { title: work.title })}
	/>

	<Menu
		label={statusLabel(status)}
		sections={statusSections(status)}
		onselect={chooseStatus}
		disabled={busy}
	/>
</div>

{#if clearing}
	<div class="row confirm" role="group" aria-label={t('web.book.clearGroup')}>
		<span>{t('web.book.clearQuestion', { stars: starsText(rating) })}</span>
		<button class="btn small" type="button" disabled={busy} onclick={clearRating}>
			{t('common.clearRating')}
		</button>
		<button class="btn secondary small" type="button" onclick={() => (clearing = false)}>
			{t('common.keepRating')}
		</button>
	</div>
{/if}

{#if error && dialog !== 'review'}<p class="alert" role="alert">{error}</p>{/if}
{#if note}
	<p class="alert ok" role="status">
		{note.text}
		{#if note.workId}
			<a href={resolve('/works/[id]', { id: String(note.workId) })}>{t('web.book.openIt')}</a>
		{/if}
	</p>
{/if}

{#if clippings > 0}
	<p class="clippings">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
		<a href={clippingsHref(work.id)}>
			{t('web.clippings.count', { count: clippings })} <span aria-hidden="true">→</span>
		</a>
	</p>
{/if}

{#if review && reads}
	<section class="review" aria-label={t('common.yourReview')}>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
		<a class="line" href={journalLink(!hasText(review))}>
			{#if review.rating_half_stars}<Stars halfStars={review.rating_half_stars} />{/if}
			<!-- Plain text only: never {@html}. -->
			<span class="words">{hasText(review) ? review.body : t('web.journal.writeReview')}</span>
			<span aria-hidden="true">→</span>
		</a>
	</section>
{/if}

{#if dialog === 'review'}
	<ReviewDialog
		mode="prompt"
		body={draftOf(work.id)?.body ?? review?.body ?? ''}
		{busy}
		{error}
		onsave={saveReview}
		oninput={draftReview}
		onskip={() => {
			setDraft(work.id, null);
			dialog = null;
			error = null;
		}}
		onclose={() => {
			dialog = null;
			error = null;
		}}
	/>
{:else if dialog === 'history'}
	<Lazy
		load={() => import('./ReadingHistoryDialog.svelte')}
		props={{ workId: work.id, reads: reads ?? [], onchanged: reloadReads, onclose: close }}
	/>
{:else if dialog === 'follow'}
	<Lazy
		load={() => import('./FollowVoiceDialog.svelte')}
		props={{ workId: work.id, onclose: close }}
	/>
{:else if dialog === 'send'}
	<Lazy
		load={() => import('./SendToEreaderDialog.svelte')}
		props={{ files: sendable, onclose: close }}
	/>
{:else if dialog === 'notes'}
	<Lazy
		load={() => import('./NotesDialog.svelte')}
		props={{ workId: work.id, items, onclose: close }}
	/>
{:else if dialog === 'details'}
	<Lazy
		load={() => import('./FileDetailsDialog.svelte')}
		props={{ work, items, admin, onclose: close }}
	/>
{:else if dialog === 'identify' && work.can_identify}
	<Lazy
		load={() => import('./IdentifyDialog.svelte')}
		props={{ work, admin, onchanged: changed, onclose: close }}
	/>
{:else if dialog === 'edit' && admin}
	<Lazy
		load={() => import('./EditWorkDialog.svelte')}
		props={{
			work,
			comic: items.some((i) => i.item.kind === 'comic'),
			onchanged: changed,
			onclose: close
		}}
	/>
{:else if dialog === 'split' && admin}
	<Lazy
		load={() => import('./SplitDialog.svelte')}
		props={{
			items,
			onsplit: async (workId: number) => {
				await changed();
				note = { text: t('web.book.movedOwn'), workId };
			},
			onclose: close
		}}
	/>
{:else if dialog === 'merge' && admin}
	<Lazy
		load={() => import('./MergeDialog.svelte')}
		props={{ work, onmerged: merged, onclose: close }}
	/>
{:else if dialog === 'delete' && admin}
	<Lazy
		load={() => import('./DeleteBookDialog.svelte')}
		props={{ title: work.title, items, ondeleted: deleted, onclose: close }}
	/>
{/if}

<style>
	.clippings {
		margin: 0 0 var(--space-3);
		font-size: var(--text-sm);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
		margin: var(--space-4) 0 var(--space-3);
	}

	.split {
		display: inline-flex;
		align-items: stretch;
		gap: 1px;
	}

	.split :global(> .btn) {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
	}

	.split:has(:global(.caret)) :global(> .btn) {
		border-top-right-radius: 0;
		border-bottom-right-radius: 0;
	}

	.split :global(.caret) {
		border-top-left-radius: 0;
		border-bottom-left-radius: 0;
		height: 100%;
	}

	.corner {
		position: absolute;
		top: 0;
		right: 0;
	}

	.corner :global(.gear) {
		display: inline-flex;
		align-items: center;
		padding: 0.55rem 0.7rem;
	}

	.confirm {
		margin-bottom: var(--space-3);
	}

	.review {
		margin-bottom: var(--space-4);
		max-width: 65ch;
	}

	.line {
		display: flex;
		gap: var(--space-2);
		align-items: center;
		padding: var(--space-2) var(--space-3);
		border-left: 3px solid var(--border-strong);
		color: var(--text);
		text-decoration: none;
	}

	.line:hover {
		background: var(--accent-soft);
		color: var(--text);
	}

	.words {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
