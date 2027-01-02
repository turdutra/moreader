<script lang="ts">
	import { resolve } from '$app/paths';
	import { onMount, untrack } from 'svelte';
	import { annotationsExportUrl, reader2Supported, type Annotation } from '../api/reader2';
	import { audioBookmarkLocator, audioPositionOf } from '../annotations/list';
	import { AnnotationStore } from '../annotations/store.svelte';
	import { formatClock } from '../format';
	import { intlLocale, t } from '../i18n/index.svelte';
	import { session } from '../session.svelte';
	import type { ClippingEntry } from '../api/journal';
	import { DEFAULT_SPAN_S, SPAN_CHOICES, momentClipping, spotOf } from '../journal/clippings';
	import { clippingId } from '../journal/dialogs';
	import { saved, saveClipping } from '../journal/saved.svelte';
	import ReaderClippings from './ReaderClippings.svelte';
	import VisitBanner from './VisitBanner.svelte';
	import {
		FORWARD_S,
		REWIND_S,
		SPEEDS,
		closePlayer,
		continueFromHere,
		keepListening,
		currentFileId,
		forward,
		goToChapter,
		goInStep,
		stayInStep,
		nextChapter,
		openAudio,
		player,
		previousChapter,
		rewind,
		seek,
		setChapterKeys,
		setRate,
		setRewindAfterPause,
		setSleep,
		togglePlay,
		undoJump
	} from '../player/player.svelte';
	import { SLEEP_MINUTES, sleepLabel } from '../player/sleepTimer';
	import AnnotationsPanel from './AnnotationsPanel.svelte';
	import { visiting } from '../reader/visit.svelte';
	import Cover from './Cover.svelte';
	import InStepBanner from './InStepBanner.svelte';
	import NoteDialog from './NoteDialog.svelte';

	let expanded = $state(false);
	let bar: HTMLElement | undefined = $state();
	// While the thumb is dragged the slider shows the drag, not the playback position.
	let dragging = $state<number | null>(null);

	// Bookmarks (ADR 0020): loaded with each audiobook, on a server that has them.
	let store = $state.raw<AnnotationStore | null>(null);
	/** The bookmark being made: its time is the one at the press of the button. */
	let draft = $state.raw<{ position: number; file: number | null } | null>(null);
	let draftNote = $state('');
	let saving = $state(false);
	const bookmarks = $derived(store?.list.filter((a) => a.kind === 'bookmark') ?? []);

	// "Save moment" (ADR 0023): what was just heard, up to the press of the button.
	let moment = $state.raw<{ at: number; itemId: number; id: string } | null>(null);
	let momentError = $state<string | null>(null);
	let span = $state<number>(DEFAULT_SPAN_S);

	async function saveMoment(note: string) {
		const sent = moment;
		if (!sent || saving) return;
		saving = true;
		momentError = null;
		const made = await saveClipping(
			sent.itemId,
			{ ...momentClipping(sent.at, span, note), id: sent.id },
			(message) => {
				if (moment === sent) momentError = message;
				else saved.error = message;
			}
		);
		saving = false;
		if (made && moment === sent) moment = null;
	}

	/** "1:02:03 – 1:02:33": what the moment covers. */
	function momentRange(at: number): string {
		const { position_s } = momentClipping(at, span);
		return `${formatClock(position_s ?? 0)} – ${formatClock(at)}`;
	}

	function playClipping(c: ClippingEntry) {
		const spot = spotOf(c);
		if (player.itemId === null || spot.position === null) return;
		void openAudio(player.itemId, {
			autoplay: true,
			moment: { at: spot.position, span: spot.span }
		});
	}

	$effect(() => {
		const id = player.itemId;
		const on = reader2Supported(session.info);
		untrack(() => {
			draft = null;
			moment = null;
			store = id !== null && on ? new AnnotationStore(id) : null;
			void store?.load();
		});
	});

	function startBookmark() {
		draft = { position: player.position, file: currentFileId() };
		draftNote = '';
	}

	async function saveBookmark(event: SubmitEvent) {
		event.preventDefault();
		if (!store || !draft || saving) return;
		saving = true;
		const note = draftNote.trim();
		const made = await store.add({
			kind: 'bookmark',
			locator: audioBookmarkLocator(draft.position, draft.file),
			...(note ? { note } : {})
		});
		saving = false;
		if (made) draft = null;
	}

	function jumpTo(a: Annotation) {
		const position = audioPositionOf(a);
		if (position !== null) seek(position);
	}

	const shown = $derived(dragging ?? player.position);
	const sleepText = $derived(sleepLabel(player.sleep, player.clock));
	const chapter = $derived(player.chapters[player.chapterIndex]?.title ?? '');
	const remaining = $derived(
		player.total > 0 ? Math.max(0, player.total - shown) / player.rate : 0
	);

	// The page leaves room for the bar (the reader pages do too).
	onMount(() => {
		if (!bar || typeof ResizeObserver === 'undefined') return;
		const observer = new ResizeObserver(() => {
			document.documentElement.style.setProperty('--miniplayer-h', `${bar?.offsetHeight ?? 0}px`);
		});
		observer.observe(bar);
		return () => {
			observer.disconnect();
			document.documentElement.style.removeProperty('--miniplayer-h');
		};
	});

	function commitSeek(event: Event) {
		const value = Number((event.currentTarget as HTMLInputElement).value);
		dragging = null;
		seek(value);
	}

	function onSpeed(event: Event) {
		setRate(Number((event.currentTarget as HTMLSelectElement).value));
	}

	function checked(event: Event): boolean {
		return (event.currentTarget as HTMLInputElement).checked;
	}

	/** When a mark was made: the time, with the day for an older one. */
	function markedAt(ms: number): string {
		const when = new Date(ms);
		const today = when.toDateString() === new Date().toDateString();
		return when.toLocaleString(intlLocale(), {
			...(today ? {} : { day: 'numeric', month: 'short' }),
			hour: '2-digit',
			minute: '2-digit'
		});
	}

	function sleepOff() {
		setSleep(null);
	}
</script>

<section
	class="player"
	aria-label={t('web.player.label')}
	bind:this={bar}
	data-testid="mini-player"
>
	{#if expanded}
		<div class="panel">
			<div class="row">
				<label class="field">
					<span>{t('common.speed')}</span>
					<select value={player.rate} onchange={onSpeed}>
						{#each SPEEDS as speed (speed)}
							<option value={speed}>{speed}×</option>
						{/each}
					</select>
				</label>
				<div class="field">
					<span>{t('common.sleepTimer')}{player.sleep ? ` · ${sleepText}` : ''}</span>
					<div class="sleep">
						{#each SLEEP_MINUTES as minutes (minutes)}
							<button class="chip" onclick={() => setSleep({ kind: 'minutes', minutes })}>
								{t('common.minutesShort', { minutes })}
							</button>
						{/each}
						<button class="chip" onclick={() => setSleep({ kind: 'chapter' })}>
							{t('common.endOfChapter')}
						</button>
						{#if player.sleep}
							<button class="chip off" onclick={sleepOff}>{t('common.off')}</button>
						{/if}
					</div>
				</div>
			</div>

			<fieldset class="switches">
				<legend>{t('common.controls')}</legend>
				<label>
					<input
						type="checkbox"
						checked={player.rewindAfterPause}
						onchange={(e) => setRewindAfterPause(checked(e))}
					/>
					{t('common.rewindAfterPause')}
				</label>
				<label>
					<input
						type="checkbox"
						checked={player.chapterKeys}
						onchange={(e) => setChapterKeys(checked(e))}
					/>
					{t('web.player.chapterKeys')}
				</label>
			</fieldset>

			{#if store && player.workId !== null}
				<section aria-label={t('common.bookmarks')}>
					<AnnotationsPanel
						list={bookmarks}
						loading={store.loading}
						error={store.error}
						exportHref={annotationsExportUrl(player.workId)}
						empty={t('web.player.noBookmarks')}
						onjump={jumpTo}
						onupdate={(a, patch) => void store?.update(a.id, patch)}
						ondelete={(a) => void store?.remove(a.id)}
					/>
				</section>
			{/if}

			{#if player.chapters.length > 0}
				<ol class="chapters" aria-label={t('common.chapters')}>
					{#each player.chapters as c, i (i)}
						<li>
							<button
								class={{ active: i === player.chapterIndex }}
								aria-current={i === player.chapterIndex ? 'true' : undefined}
								onclick={() => goToChapter(i)}
							>
								<span class="n">{i + 1}</span>
								<span class="name">{c.title}</span>
								<span class="len">{formatClock(c.start_s)}</span>
							</button>
						</li>
					{/each}
				</ol>
			{/if}

			{#if player.marks.length > 0}
				<details class="history">
					<summary>{t('common.whereIWas')}</summary>
					<ol aria-label={t('common.whereIWas')}>
						{#each player.marks as m, i (i)}
							<li>
								<button onclick={() => seek(m.position_s)}>
									<span class="time">{formatClock(m.position_s)}</span>
									<span>{m.kind === 'jump' ? t('common.jumped') : t('common.paused')}</span>
									<span class="len">{markedAt(m.at)}</span>
								</button>
							</li>
						{/each}
					</ol>
				</details>
			{/if}
		</div>
	{/if}

	<!-- Always there, so that a screen reader hears the offer when it appears. -->
	<div class="undo" role="status">
		{#if player.undo !== null}
			<button class="btn small secondary" onclick={undoJump}>
				{t('common.backToTime', { time: formatClock(player.undo) })}
			</button>
		{/if}
	</div>

	{#if draft}
		<form class="draft" onsubmit={saveBookmark} aria-label={t('web.player.newBookmark')}>
			<span>{t('web.player.bookmarkAt', { time: formatClock(draft.position) })}</span>
			<input
				aria-label={t('web.player.noteLabel')}
				placeholder={t('web.player.notePlaceholder')}
				maxlength="2000"
				bind:value={draftNote}
				onkeydown={(e) => e.key === 'Escape' && (draft = null)}
			/>
			<button class="btn small" type="submit" disabled={saving}>{t('common.save')}</button>
			<button class="btn small secondary" type="button" onclick={() => (draft = null)}>
				{t('common.cancel')}
			</button>
			{#if store?.error}<span class="error" role="alert">{store.error}</span>{/if}
		</form>
	{/if}

	<VisitBanner itemId={player.itemId} oncontinue={continueFromHere} onkeep={keepListening} />

	{#if player.inStep && !visiting(player.itemId)}
		<InStepBanner other="read" title={player.inStep.title} ongo={goInStep} onstay={stayInStep} />
	{/if}

	{#if moment}
		<NoteDialog
			title={t('web.clippings.saveMoment')}
			busy={saving}
			error={momentError}
			onsave={(note) => void saveMoment(note)}
			onclose={() => (moment = null)}
		>
			<p>
				{t('web.clippings.momentAt', { time: formatClock(moment.at) })}
				<span class="muted">{momentRange(moment.at)}</span>
			</p>
			<label class="field">
				<span>{t('web.clippings.span')}</span>
				<select bind:value={span} disabled={saving}>
					{#each SPAN_CHOICES as s (s)}
						<option value={s}>{t('web.clippings.lastSeconds', { seconds: s })}</option>
					{/each}
				</select>
			</label>
		</NoteDialog>
	{/if}

	<div class="bar">
		{#if player.workId !== null}
			<a class="art" href={resolve('/works/[id]', { id: String(player.workId) })} tabindex="-1">
				<Cover
					workId={player.workId}
					title={player.title}
					hasCover={player.coverUrl !== null}
					eager
				/>
			</a>
		{/if}

		<div class="meta">
			{#if player.workId !== null}
				<a class="title" href={resolve('/works/[id]', { id: String(player.workId) })}>
					{player.title || t('common.loading')}
				</a>
			{:else}
				<span class="title">{t('common.loading')}</span>
			{/if}
			<span class="sub muted">
				{#if player.status === 'error'}
					<span class="error" role="alert">{player.error}</span>
				{:else if chapter}
					{chapter}
				{:else}
					{player.authors}
				{/if}
			</span>
		</div>

		<div class="controls">
			<button class="icon" aria-label={t('web.player.previousChapter')} onclick={previousChapter}>
				⏮
			</button>
			<button
				class="icon"
				aria-label={t('web.player.back', { seconds: REWIND_S })}
				onclick={rewind}
			>
				−{REWIND_S}
			</button>
			<button
				class="icon play"
				aria-label={player.playing ? t('common.pause') : t('common.play')}
				disabled={player.status === 'loading'}
				onclick={() =>
					player.status === 'error' && player.itemId !== null
						? openAudio(player.itemId, { autoplay: true })
						: togglePlay()}
			>
				{player.status === 'loading' || player.buffering ? '…' : player.playing ? '⏸' : '▶'}
			</button>
			<button
				class="icon"
				aria-label={t('web.player.forward', { seconds: FORWARD_S })}
				onclick={forward}
			>
				+{FORWARD_S}
			</button>
			<button class="icon" aria-label={t('web.player.nextChapter')} onclick={nextChapter}>⏭</button>
		</div>

		<div class="seek">
			<span class="time">{formatClock(shown)}</span>
			<input
				type="range"
				aria-label={t('web.player.position')}
				min="0"
				max={Math.max(1, Math.floor(player.total))}
				step="1"
				value={Math.floor(shown)}
				disabled={player.status !== 'ready' || player.total <= 0}
				oninput={(e) => (dragging = Number((e.currentTarget as HTMLInputElement).value))}
				onchange={commitSeek}
			/>
			<span class="time" title={t('web.player.timeLeft')}>−{formatClock(remaining)}</span>
		</div>

		<div class="side">
			<button
				class="icon"
				aria-label={t('web.clippings.saveMoment')}
				title={t('web.clippings.saveMoment')}
				disabled={player.status !== 'ready'}
				onclick={() => {
					if (player.itemId === null) return;
					momentError = null;
					moment = { at: player.position, itemId: player.itemId, id: clippingId() };
					draft = null;
				}}
			>
				✂
			</button>
			{#if player.workId !== null && player.itemId !== null}
				<ReaderClippings
					workId={player.workId}
					itemId={player.itemId}
					onjump={playClipping}
					buttonClass="clip-menu"
					up
				/>
			{/if}
			{#if store}
				<button
					class="icon"
					aria-label={t('web.player.bookmarkMoment')}
					title={t('web.player.bookmarkMoment')}
					disabled={player.status !== 'ready'}
					onclick={startBookmark}
				>
					<svg class="glyph" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
						<path d="M6 3h12v18l-6-4-6 4z" />
					</svg>
				</button>
			{/if}
			<button
				class="icon"
				aria-expanded={expanded}
				aria-label={expanded ? t('web.player.hideSettings') : t('web.player.showSettings')}
				onclick={() => (expanded = !expanded)}
			>
				{expanded ? '▾' : '▴'}
			</button>
			<button class="icon" aria-label={t('web.player.close')} onclick={() => closePlayer()}>
				✕
			</button>
		</div>
	</div>
</section>

<style>
	.player {
		position: fixed;
		inset: auto 0 0 0;
		z-index: 40;
		background: var(--surface);
		border-top: 1px solid var(--border);
		box-shadow: 0 -4px 16px rgb(var(--shadow-color) / 0.12);
		padding-bottom: env(safe-area-inset-bottom, 0px);
	}

	.bar {
		display: grid;
		grid-template-columns: 3rem minmax(0, 1fr) auto auto;
		grid-template-areas:
			'art meta controls side'
			'seek seek seek seek';
		align-items: center;
		gap: 0.25rem 0.75rem;
		padding: 0.5rem clamp(0.75rem, 3vw, 1.5rem);
		max-width: 72rem;
		margin: 0 auto;
	}

	.art {
		grid-area: art;
		display: block;
	}

	.meta {
		grid-area: meta;
		display: grid;
		min-width: 0;
		line-height: 1.25;
	}

	.title {
		font-weight: 600;
		color: var(--text);
		text-decoration: none;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.sub {
		font-size: 0.82rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.error {
		color: var(--danger);
	}

	.controls {
		grid-area: controls;
		display: flex;
		gap: 0.15rem;
		align-items: center;
	}

	.side {
		grid-area: side;
		display: flex;
		gap: 0.15rem;
	}

	.seek {
		grid-area: seek;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		gap: 0.6rem;
		align-items: center;
	}

	.seek input {
		width: 100%;
		margin: 0;
		accent-color: var(--accent);
	}

	.time {
		font-variant-numeric: tabular-nums;
		font-size: 0.8rem;
		color: var(--muted);
		min-width: 3.2rem;
	}

	.time:last-child {
		text-align: right;
	}

	.side :global(.clip-menu) {
		min-width: 2.4rem;
		height: 2.4rem;
		border: 0;
		border-radius: 999px;
		background: transparent;
		color: var(--text);
		cursor: pointer;
	}

	.icon {
		min-width: 2.4rem;
		height: 2.4rem;
		border: 0;
		border-radius: 999px;
		background: transparent;
		color: var(--text);
		font-size: 0.95rem;
		font-variant-numeric: tabular-nums;
		cursor: pointer;
	}

	.icon:hover:not(:disabled) {
		background: var(--bg);
	}

	.icon:disabled {
		opacity: 0.5;
		cursor: default;
	}

	.icon.play {
		background: var(--accent);
		color: var(--accent-text);
		width: 2.8rem;
		height: 2.8rem;
		font-size: 1.1rem;
	}

	.panel {
		max-width: 72rem;
		margin: 0 auto;
		padding: 0.75rem clamp(0.75rem, 3vw, 1.5rem) 0;
		display: grid;
		gap: 0.75rem;
		max-height: 55vh;
		overflow-y: auto;
		border-bottom: 1px solid var(--border);
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem 2rem;
	}

	.field {
		display: grid;
		gap: 0.3rem;
		font-size: 0.85rem;
		color: var(--muted);
	}

	.sleep {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.draft {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		align-items: center;
		max-width: 72rem;
		margin: 0 auto;
		padding: var(--space-2) clamp(0.75rem, 3vw, 1.5rem) 0;
		font-size: var(--text-sm);
	}

	.draft input {
		flex: 1 1 10rem;
	}

	.glyph {
		width: 1.2rem;
		height: 1.2rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linejoin: round;
		vertical-align: middle;
	}

	.chip {
		border: 1px solid var(--border);
		background: var(--bg);
		color: var(--text);
		border-radius: 999px;
		padding: 0.25rem 0.7rem;
		font-size: 0.85rem;
		cursor: pointer;
	}

	.chip.off {
		color: var(--danger);
	}

	.switches {
		display: grid;
		gap: 0.3rem;
		margin: 0;
		padding: 0;
		border: 0;
		font-size: 0.85rem;
	}

	.switches legend {
		padding: 0;
		color: var(--muted);
	}

	.undo {
		display: flex;
		justify-content: center;
	}

	.undo button {
		margin-top: var(--space-2);
	}

	.history {
		margin-bottom: 0.75rem;
	}

	.history summary {
		cursor: pointer;
		font-size: 0.85rem;
		color: var(--muted);
	}

	.history ol {
		list-style: none;
		margin: 0.3rem 0 0;
		padding: 0;
		border: 1px solid var(--border);
		border-radius: 8px;
	}

	.history li + li {
		border-top: 1px solid var(--border);
	}

	.history button {
		display: grid;
		grid-template-columns: 5rem 1fr auto;
		gap: 0.5rem;
		width: 100%;
		padding: 0.45rem 0.7rem;
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: left;
		cursor: pointer;
	}

	.history button:hover {
		background: var(--bg);
	}

	.chapters {
		list-style: none;
		margin: 0;
		padding: 0;
		border: 1px solid var(--border);
		border-radius: 8px;
		margin-bottom: 0.75rem;
	}

	.chapters li + li {
		border-top: 1px solid var(--border);
	}

	.chapters button {
		display: grid;
		grid-template-columns: 2rem 1fr auto;
		gap: 0.5rem;
		width: 100%;
		padding: 0.45rem 0.7rem;
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: left;
		cursor: pointer;
	}

	.chapters button:hover,
	.chapters button.active {
		background: var(--bg);
	}

	.chapters button.active {
		font-weight: 600;
		box-shadow: inset 3px 0 var(--accent);
	}

	.n,
	.len {
		color: var(--muted);
		font-variant-numeric: tabular-nums;
	}

	.name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	@media (max-width: 38rem) {
		.bar {
			grid-template-columns: 2.6rem minmax(0, 1fr) auto;
			grid-template-areas:
				'art meta side'
				'controls controls controls'
				'seek seek seek';
		}

		.controls {
			justify-content: space-between;
		}
	}
</style>
