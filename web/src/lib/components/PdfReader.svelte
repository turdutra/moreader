<script lang="ts">
	import { t } from '../i18n/index.svelte';
	import { onDestroy, onMount, tick, untrack } from 'svelte';
	import type { ProgressInfo } from '../api/progress';
	import { annotationsExportUrl, type Annotation } from '../api/reader2';
	import { annotationLocator, highlightColor, textOf } from '../annotations/list';
	import { errorMessage } from '../format';
	import type { ClippingEntry, ClippingRect } from '../api/journal';
	import { pageClipping, spotOf, type Spot } from '../journal/clippings';
	import { longPress } from '../journal/longPress';
	import { WHOLE_PAGE } from '../journal/rect';
	import { clippingDialogOpen, clippingId } from '../journal/dialogs';
	import { saved, saveClipping } from '../journal/saved.svelte';
	import { rangeOfQuote, spanOfRange, textNodes } from '../reader/domText';
	import { PDF_TYPE, pdfLocator, pdfPageOf, pdfPercent, parseLocator } from '../reader/locator';
	import type { Box } from '../reader/popover';
	import { quoteOf, type TextQuote } from '../reader/textAnchor';
	import { ReaderTools } from '../reader/tools.svelte';
	import type { SearchHit } from '../search/results';
	import { session } from '../session.svelte';
	import AnnotationsPanel from './AnnotationsPanel.svelte';
	import CropDialog from './CropDialog.svelte';
	import NoteDialog from './NoteDialog.svelte';
	import Menu from './Menu.svelte';
	import ReaderClippings from './ReaderClippings.svelte';
	import ReturnButton from './ReturnButton.svelte';
	import SearchPanel from './SearchPanel.svelte';
	import SelectionPopup from './SelectionPopup.svelte';
	import { browserStorage, pace, showTimeLeft, timeLeft } from '../reading/pace';
	import { countWords } from '../reading/screens';
	import { createReadingTimer } from '../reading/timer';
	import { createPdfEngine, type PdfEngine } from '../reader/pdf';
	import { clampPage, nextZoom, parsePageInput, type FitMode } from '../reader/pdfMath';
	import { createProgressSaver, nowSeconds, type ProgressSaver } from '../reader/progressSaver';
	import { endVisit, leaveItem, startLook, startVisit, visiting } from '../reader/visit.svelte';
	import { ReturnPoint } from '../reader/returnPoint.svelte';
	import VisitBanner from './VisitBanner.svelte';

	interface Props {
		itemId: number;
		fileUrl: string;
		title: string;
		backHref: string;
		initial: ProgressInfo | null;
		/** For the annotation export, and the language of the dictionary. */
		workId: number;
		workLanguage?: string | null;
		/** Opened from a clipping: go there instead of the saved position. */
		spot?: Spot | null;
		/** "Just look" (ADR 0039): nothing is kept until "Keep this place". */
		look?: boolean;
	}

	let {
		itemId,
		fileUrl,
		title,
		backHref,
		initial,
		workId,
		workLanguage = null,
		spot = null,
		look = false
	}: Props = $props();

	// Before anything can be saved or timed.
	if (untrack(() => look && !spot)) startLook(untrack(() => itemId));

	let canvas: HTMLCanvasElement | undefined = $state();
	let scroller: HTMLElement | undefined = $state();
	let engine: PdfEngine | null = null;
	let saver: ProgressSaver | null = null;

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let failure = $state<string | null>(null);
	let pages = $state(0);
	let page = $state(1);
	let pageText = $state('1');
	let fit = $state<FitMode>('width');
	let zoom = $state(1);
	let scale = $state(1);
	let rendering = $state(false);
	let conflict = $state<ProgressInfo | null>(null);
	let tracking = false;
	let box = { width: 0, height: 0 };

	const percent = $derived(pages > 0 ? Math.round(pdfPercent(page, pages)) : 0);

	// --- annotations and search (ADR 0020), on the text layer over the page ---
	const tools = new ReaderTools({
		itemId: untrack(() => itemId),
		info: session.info,
		language: () => workLanguage,
		clearSelection: () => window.getSelection()?.removeAllRanges()
	});
	let sheet: HTMLElement | undefined = $state();
	let textEl: HTMLElement | undefined = $state();
	let stage: HTMLElement | undefined = $state();
	let stageWidth = $state(0);
	let stageHeight = $state(0);
	/** The page whose text layer is in place (0: none). */
	let textPage = $state(0);
	let panel = $state<'none' | 'notes' | 'search'>('none');
	let searching = $state(false);
	let searchPanel: SearchPanel | undefined = $state();
	/** Rectangles over the page, relative to it: highlights and the found match. */
	let boxes = $state.raw<(Box & { id: string; color: string })[]>([]);
	let flash = $state.raw<Box[]>([]);
	/** A passage to outline once its page's text is there. */
	let wanted: { page: number; quote: Partial<TextQuote> } | null = null;
	let flashTimer: ReturnType<typeof setTimeout> | undefined;
	let selectionTimer: ReturnType<typeof setTimeout> | undefined;

	const bookmarksHere = $derived(
		tools.bookmarks.filter((a) => parseLocator(a.locator)?.locations?.position === page)
	);

	// --- clippings (ADR 0023) ---
	/** The region of the clipping that was opened, on its page. */
	let region = $state.raw<{ page: number; rect: ClippingRect } | null>(null);
	/** The page as an image while its region is being chosen. */
	let cropping = $state.raw<{ page: number; src: string } | null>(null);
	let saving = $state(false);
	let cropError = $state<string | null>(null);

	function startCrop() {
		if (!canvas || phase !== 'ready' || rendering) return;
		tools.close();
		cropError = null;
		cropping = { page, src: canvas.toDataURL('image/jpeg', 0.9) };
	}

	async function savePage(n: number, rect: ClippingRect, note = '') {
		// The dialog this is sent from: only that one is closed or told.
		const sent = noting ?? cropping;
		const current = () => sent !== null && sent === (noting ?? cropping);
		saving = true;
		cropError = null;
		const body = pageClipping(n - 1, rect, note);
		const made = await saveClipping(
			itemId,
			noting ? { ...body, id: noting.id } : body,
			// With the dialog open the message goes inside it.
			sent
				? (message) => {
						if (current()) cropError = message;
						else saved.error = message;
					}
				: undefined
		);
		saving = false;
		if (made && current()) cropping = noting = null;
	}

	/** The page whose note is being asked for ("Save page"). */
	let noting = $state.raw<{ page: number; id: string } | null>(null);

	/** Go back to a saved page without it counting as reading. */
	function returnTo(n: number) {
		tools.close();
		flash = [];
		region = null;
		goTo(n);
		tracking = false;
		setTimeout(() => (tracking = true), 400);
	}

	// --- time spent reading and time left (ADR 0039) ---
	const timer = createReadingTimer(
		untrack(() => itemId),
		'pdf',
		() => (paces += 1)
	);
	const withTimeLeft = showTimeLeft(browserStorage());
	let paces = $state(0);
	let turning = false;
	const left = $derived.by(() => {
		void paces;
		if (!withTimeLeft || phase !== 'ready') return null;
		return timeLeft(pace(browserStorage(), 'pdf'), null, pages - page);
	});

	/** Time the page on screen; its words, when the file has text, once they are read. */
	$effect(() => {
		const n = page;
		void visiting(itemId);
		if (phase !== 'ready') return;
		const turned = turning;
		turning = false;
		void (engine?.pageText(n) ?? Promise.resolve(''))
			.catch(() => '')
			.then((text) => {
				if (n !== page) return;
				timer.page({ id: String(n), words: text.trim() ? countWords(text) : null }, turned);
			});
	});

	/** A page turn of the user ends a visit, when there is a page to turn to. */
	function turn(delta: 1 | -1) {
		const next = clampPage(page + delta, pages);
		if (next !== page) {
			endVisit(itemId);
			back.turned();
			turning = true;
		}
		goTo(next);
	}

	/** The page before a jump. */
	const back = new ReturnPoint<number>();

	/** Go somewhere else in the book (slider, page number, search, highlight), with a way back. */
	function jumpTo(n: number, move: (n: number) => void = goTo) {
		const from = page;
		// While visiting a clipping the way back is there already, to the saved page.
		const looking = visiting(itemId);
		move(n);
		if (page !== from && !looking) back.jumped(from);
	}

	function goBackToPlace() {
		const place = back.take();
		if (place !== null) goTo(place);
	}

	/** Go to the place of a clipping: the quote flashed, the region outlined. */
	function showClipping(at: Spot) {
		const n = at.page !== null ? at.page + 1 : pdfPageOf(at.locator, pages);
		if (n === null) return;
		if (!visiting(itemId)) {
			void saver?.flush();
			const from = page;
			startVisit(itemId, () => returnTo(from));
		}
		region = at.rect ? { page: clampPage(n, pages), rect: at.rect } : null;
		showOn(n, at.locator ? textOf({ locator: at.locator }) : {});
	}

	function jumpToClipping(c: ClippingEntry) {
		showClipping(spotOf(c));
	}

	/** Where a quoted passage is on the page, one rectangle per line. */
	function rectsOf(quote: Partial<TextQuote>, progression?: number): Box[] {
		if (!textEl || !sheet) return [];
		const range = rangeOfQuote(textEl, quote, progression);
		if (!range) return [];
		const origin = sheet.getBoundingClientRect();
		return [...range.getClientRects()]
			.filter((r) => r.width > 0 && r.height > 0)
			.map((r) => ({
				left: r.left - origin.left,
				top: r.top - origin.top,
				width: r.width,
				height: r.height
			}));
	}

	function paint() {
		if (textPage !== page) {
			boxes = [];
			return;
		}
		boxes = tools.store.list.flatMap((a) => {
			const locator = a.kind === 'highlight' ? parseLocator(a.locator) : null;
			if (locator?.locations?.position !== page) return [];
			return rectsOf(textOf(a), locator.locations.progression).map((r) => ({
				...r,
				id: a.id,
				color: highlightColor(a.color)
			}));
		});
		if (wanted?.page === page) {
			flash = rectsOf(wanted.quote);
			wanted = null;
			clearTimeout(flashTimer);
			flashTimer = setTimeout(() => (flash = []), 2500);
			if (flash[0] && scroller && sheet) {
				scroller.scrollTop = Math.max(
					0,
					sheet.offsetTop + flash[0].top - scroller.clientHeight / 3
				);
			}
		}
	}

	$effect(() => {
		void tools.store.list;
		void textPage;
		untrack(paint);
	});

	async function layText(n: number, atScale: number) {
		await tick();
		if (!engine || !textEl) return;
		try {
			if (await engine.renderText(textEl, n, atScale)) {
				textPage = n;
				paint();
			}
		} catch {
			// The page is still readable; only selecting and highlighting on it is not possible.
		}
	}

	/** The words selected on the page, for the popup. */
	function readSelection() {
		const selection = window.getSelection();
		// Selecting words of the popup itself (a definition) keeps it open.
		if (selection?.anchorNode?.parentElement?.closest('.popup')) return;
		if (!textEl || !stage || !selection || selection.isCollapsed || selection.rangeCount === 0) {
			return tools.select(null);
		}
		const range = selection.getRangeAt(0);
		if (!textEl.contains(range.commonAncestorContainer)) return tools.select(null);
		const text = selection.toString().replace(/\s+/g, ' ').trim();
		const nodes = textNodes(textEl);
		const span = spanOfRange(nodes, range);
		if (!text || !span) return tools.select(null);
		// pdf.js ends a line with <br>: keep the words of two lines apart.
		const strs = nodes.map(
			(node) => node.data + (node.parentElement?.nextElementSibling?.localName === 'br' ? '\n' : '')
		);
		const quote = quoteOf(strs, span);
		const r = range.getBoundingClientRect();
		const origin = stage.getBoundingClientRect();
		tools.select({
			text,
			rect: {
				left: r.left - origin.left,
				top: r.top - origin.top,
				width: r.width,
				height: r.height
			},
			locator: annotationLocator(
				{
					href: 'pdf',
					type: PDF_TYPE,
					page,
					progression: quote.progression,
					totalProgression: (page - 1 + quote.progression) / Math.max(1, pages)
				},
				{ before: quote.before, highlight: text, after: quote.after }
			)
		});
	}

	function onSelectionChange() {
		clearTimeout(selectionTimer);
		selectionTimer = setTimeout(readSelection, 150);
	}

	function onPageClick(event: MouseEvent) {
		if (!sheet || !stage || !window.getSelection()?.isCollapsed) return;
		const origin = sheet.getBoundingClientRect();
		const x = event.clientX - origin.left;
		const y = event.clientY - origin.top;
		const hit = [...boxes]
			.reverse()
			.find((b) => x >= b.left && x < b.left + b.width && y >= b.top && y < b.top + b.height);
		if (!hit) return void tools.close();
		const outer = stage.getBoundingClientRect();
		tools.openMark(hit.id, {
			...hit,
			left: hit.left + origin.left - outer.left,
			top: hit.top + origin.top - outer.top
		});
	}

	async function toggleBookmark() {
		if (phase !== 'ready' || !engine) return;
		const at = page;
		const snippet = (await engine.pageText(at).catch(() => ''))
			.replace(/\s+/g, ' ')
			.trim()
			.slice(0, 100);
		void tools.toggleBookmark(bookmarksHere, () => ({
			...pdfLocator(at, pages),
			...(snippet ? { text: { after: snippet } } : {})
		}));
	}

	/** Go to a page and outline the passage there. */
	function showOn(n: number, quote: Partial<TextQuote>) {
		if (window.matchMedia('(max-width: 36rem)').matches) panel = 'none';
		tools.close();
		flash = [];
		wanted = quote.highlight ? { page: n, quote } : null;
		if (n === page) paint();
		else goTo(n);
	}

	function jumpToAnnotation(a: Annotation) {
		const n = pdfPageOf(parseLocator(a.locator), pages);
		if (n !== null) jumpTo(n, () => showOn(n, textOf(a)));
	}

	function jumpToHit(hit: SearchHit) {
		const quote = { before: hit.before, highlight: hit.match, after: hit.after };
		if (hit.page) jumpTo(hit.page, (n) => showOn(n, quote));
	}

	function openSearch() {
		searching = true;
		panel = 'search';
		void tick().then(() => searchPanel?.focus());
	}

	function closeSearch() {
		searching = false;
		if (panel === 'search') panel = 'none';
	}

	async function draw() {
		if (!engine || !canvas || pages === 0 || box.width === 0) return;
		rendering = true;
		// The old page's text and highlights must not sit over the new one.
		textPage = 0;
		boxes = [];
		const shown = page;
		try {
			const result = await engine.render(canvas, shown, {
				fit,
				zoom,
				boxWidth: box.width,
				boxHeight: box.height
			});
			if (result) {
				scale = result.scale;
				void layText(shown, result.scale);
			}
			if (scroller) scroller.scrollTop = 0;
		} catch (e) {
			failure = errorMessage(e);
			phase = 'error';
		} finally {
			rendering = false;
		}
	}

	function goTo(next: number) {
		const clamped = clampPage(next, pages);
		pageText = String(clamped);
		if (clamped === page) return;
		tools.close();
		flash = [];
		page = clamped;
		tracking = true;
		void draw();
		savePosition();
	}

	function savePosition() {
		if (!tracking || pages === 0) return;
		saver?.save({
			locator: pdfLocator(page, pages),
			percent: pdfPercent(page, pages),
			updated_at: nowSeconds()
		});
	}

	/** "Keep this place" after "Just look". */
	function keepHere() {
		tracking = true;
		savePosition();
		void saver?.flush();
	}

	function zoomBy(dir: 1 | -1) {
		zoom = nextZoom(scale, dir);
		fit = 'custom';
		void draw();
	}

	function setFit(mode: FitMode) {
		fit = mode;
		void draw();
	}

	function submitPage(event: Event) {
		event.preventDefault();
		const n = parsePageInput(pageText, pages);
		if (n === null) pageText = String(page);
		else jumpTo(n);
	}

	function onKeydown(event: KeyboardEvent) {
		const target = event.target as HTMLElement | null;
		// A clipping dialog has its own keys, wherever the focus fell.
		if (clippingDialogOpen()) return;
		if (event.key === 'Escape') {
			if (tools.close()) return;
			if (panel === 'search') closeSearch();
			else panel = 'none';
			return;
		}
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
			event.preventDefault();
			openSearch();
			return;
		}
		if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return;
		// Keys inside a panel or popup are theirs; other shortcuts belong to the browser.
		if (target?.closest('.panel, .popup')) return;
		if (event.ctrlKey || event.metaKey || event.altKey) return;
		// Shift with the arrows extends a selection.
		if (event.shiftKey && event.key.startsWith('Arrow')) return;
		switch (event.key) {
			case 'ArrowRight':
			case 'PageDown':
				event.preventDefault();
				turn(1);
				break;
			case 'ArrowLeft':
			case 'PageUp':
				event.preventDefault();
				turn(-1);
				break;
			case 'Home':
				jumpTo(1);
				break;
			case 'End':
				jumpTo(pages);
				break;
			case '+':
			case '=':
				zoomBy(1);
				break;
			case '-':
				zoomBy(-1);
				break;
		}
	}

	// A horizontal swipe turns the page (only when the page is not wider than the screen).
	let swipe: { x: number; y: number } | null = null;
	function onPointerDown(event: PointerEvent) {
		swipe = event.pointerType === 'touch' ? { x: event.clientX, y: event.clientY } : null;
	}
	function onPointerUp(event: PointerEvent) {
		const start = swipe;
		swipe = null;
		// Dragging a selection is not a swipe.
		if (!start || !scroller || !window.getSelection()?.isCollapsed) return;
		const dx = event.clientX - start.x;
		const dy = event.clientY - start.y;
		const fitsWidth = scroller.scrollWidth <= scroller.clientWidth + 1;
		if (fitsWidth && Math.abs(dx) > 70 && Math.abs(dx) > Math.abs(dy) * 1.5) {
			turn(dx < 0 ? 1 : -1);
		}
	}

	function jumpToConflict() {
		const current = conflict;
		conflict = null;
		const n = current ? pdfPageOf(parseLocator(current.locator), pages) : null;
		if (n !== null) {
			tracking = false;
			goTo(n);
			// The user chose their newer position: whatever was being looked at is left.
			endVisit(itemId);
			setTimeout(() => (tracking = true), 400);
		}
	}

	onMount(() => {
		saver = createProgressSaver(itemId, { onStale: (current) => (conflict = current) });
		const instance = createPdfEngine();
		engine = instance;

		let resizeTimer: ReturnType<typeof setTimeout> | undefined;
		const observer = new ResizeObserver(([entry]) => {
			const { width, height } = entry.contentRect;
			const first = box.width === 0;
			box = { width, height };
			if (first) return;
			clearTimeout(resizeTimer);
			resizeTimer = setTimeout(() => void draw(), 150);
		});
		if (scroller) observer.observe(scroller);

		void (async () => {
			try {
				const info = await instance.open(fileUrl);
				pages = info.pages;
				const saved = initial ? pdfPageOf(parseLocator(initial.locator), pages) : null;
				const linked = spot
					? spot.page !== null
						? spot.page + 1
						: pdfPageOf(spot.locator, pages)
					: null;
				page = linked !== null ? clampPage(linked, pages) : (saved ?? 1);
				pageText = String(page);
				if (spot && linked !== null) {
					// Looking at a clipping does not move the saved position.
					const back = saved ?? 1;
					startVisit(itemId, () => returnTo(back));
					if (spot.rect) region = { page, rect: spot.rect };
					const quote = spot.locator ? textOf({ locator: spot.locator }) : {};
					if (quote.highlight) wanted = { page, quote };
				}
				phase = 'ready';
				// The canvas exists once the phase is ready.
				await new Promise((resolve) => requestAnimationFrame(resolve));
				if (box.width === 0 && scroller) {
					const r = scroller.getBoundingClientRect();
					box = { width: r.width, height: r.height };
				}
				await draw();
				setTimeout(() => (tracking = true), 400);
			} catch (e) {
				failure = errorMessage(e);
				phase = 'error';
			}
		})();

		return () => {
			observer.disconnect();
			clearTimeout(resizeTimer);
		};
	});

	onDestroy(() => {
		tools.dispose();
		clearTimeout(flashTimer);
		clearTimeout(selectionTimer);
		saver?.dispose();
		timer.dispose();
		leaveItem(itemId);
		void engine?.destroy();
	});
</script>

<svelte:window onkeydown={onKeydown} />
<svelte:document onselectionchange={onSelectionChange} />

<div class="reader" data-testid="pdf-reader">
	<header class="bar top">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
		<a class="back" href={backHref} aria-label={t('web.reader.backToBook')}>←</a>
		<h1 class="title">{title}</h1>

		<form class="pager" onsubmit={submitPage}>
			<button
				type="button"
				class="btn small secondary"
				aria-label={t('common.previousPage')}
				disabled={page <= 1}
				onclick={() => turn(-1)}
			>
				‹
			</button>
			<label class="visually-hidden" for="pdf-page">{t('common.page1')}</label>
			<input
				id="pdf-page"
				class="page-input"
				inputmode="numeric"
				autocomplete="off"
				bind:value={pageText}
				onfocus={(e) => (e.currentTarget as HTMLInputElement).select()}
				disabled={phase !== 'ready'}
			/>
			<span class="of">/ {pages || '…'}</span>
			<button
				type="button"
				class="btn small secondary"
				aria-label={t('common.nextPage')}
				disabled={page >= pages}
				onclick={() => turn(1)}
			>
				›
			</button>
		</form>

		<div class="actions">
			<Menu
				label={t('web.clippings.saveMenu')}
				sections={[
					{
						id: 'save',
						items: [
							{ id: 'page', label: t('web.clippings.savePage') },
							{ id: 'region', label: t('web.clippings.saveRegionMenu') }
						]
					}
				]}
				onselect={(id) => {
					if (id !== 'page') return startCrop();
					tools.close();
					cropError = null;
					noting = { page, id: clippingId() };
				}}
				disabled={phase !== 'ready' || saving}
				buttonClass="btn small secondary"
				end
			>
				{#snippet icon()}<span aria-hidden="true">✂</span>{/snippet}
			</Menu>
			<ReaderClippings
				{workId}
				{itemId}
				onjump={jumpToClipping}
				buttonClass="btn small secondary"
			/>
			{#if tools.enabled}
				<button
					class="btn small secondary"
					aria-pressed={bookmarksHere.length > 0}
					aria-label={bookmarksHere.length > 0
						? t('web.reader.removeBookmark')
						: t('web.reader.bookmarkPage')}
					disabled={phase !== 'ready'}
					onclick={() => void toggleBookmark()}
					data-testid="bookmark-toggle"
				>
					{t('common.bookmark')}
				</button>
				<button
					class="btn small secondary"
					aria-expanded={panel === 'notes'}
					onclick={() => (panel = panel === 'notes' ? 'none' : 'notes')}
				>
					{t('common.notes')}
				</button>
			{/if}
			<button
				class="btn small secondary"
				aria-expanded={panel === 'search'}
				aria-label={t('reader.searchInBook')}
				disabled={phase !== 'ready'}
				onclick={() => (panel === 'search' ? closeSearch() : openSearch())}
			>
				{t('common.search')}
			</button>
		</div>

		<div class="zoom">
			<button
				class="btn small secondary"
				aria-label={t('web.reader.zoomOut')}
				onclick={() => zoomBy(-1)}
				disabled={phase !== 'ready'}
			>
				−
			</button>
			<span class="zoom-label" aria-live="off">{Math.round(scale * 100)}%</span>
			<button
				class="btn small secondary"
				aria-label={t('web.reader.zoomIn')}
				onclick={() => zoomBy(1)}
				disabled={phase !== 'ready'}
			>
				+
			</button>
			<button
				class="btn small secondary"
				aria-pressed={fit === 'width'}
				onclick={() => setFit('width')}
				disabled={phase !== 'ready'}
			>
				{t('web.reader.fitWidth')}
			</button>
			<button
				class="btn small secondary"
				aria-pressed={fit === 'page'}
				onclick={() => setFit('page')}
				disabled={phase !== 'ready'}
			>
				{t('web.reader.fitPage')}
			</button>
		</div>
	</header>

	<div
		class="stage"
		bind:this={stage}
		bind:clientWidth={stageWidth}
		bind:clientHeight={stageHeight}
	>
		<div
			class="scroller"
			bind:this={scroller}
			onpointerdown={onPointerDown}
			onpointerup={onPointerUp}
			onscroll={() => tools.selection && onSelectionChange()}
			role="document"
		>
			{#if phase === 'error'}
				<div class="center" role="alert">
					<p>{failure}</p>
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
					<a class="btn" href={backHref}>{t('web.reader.backToBook')}</a>
				</div>
			{:else if phase === 'loading'}
				<p class="center" role="status">{t('web.reader.openingPdf')}</p>
			{:else}
				<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
				<div
					class="sheet"
					bind:this={sheet}
					onclick={onPageClick}
					{@attach longPress({
						// Holding on words selects them; holding elsewhere on the page crops it.
						when: (e) => !(e.target as Element).closest('.textLayer span'),
						onhold: startCrop
					})}
				>
					<canvas
						bind:this={canvas}
						class={{ busy: rendering }}
						aria-label={t('common.pageOf', { page, total: pages })}
					></canvas>
					{#each boxes as b, i (i)}
						<div
							class={['box', b.color]}
							style:left="{b.left}px"
							style:top="{b.top}px"
							style:width="{b.width}px"
							style:height="{b.height}px"
						></div>
					{/each}
					{#each flash as b, i (i)}
						<div
							class="box found"
							style:left="{b.left}px"
							style:top="{b.top}px"
							style:width="{b.width}px"
							style:height="{b.height}px"
						></div>
					{/each}
					{#if region && region.page === page && !rendering}
						<div
							class="outline"
							data-testid="clip-region"
							style:left="{region.rect.x * 100}%"
							style:top="{region.rect.y * 100}%"
							style:width="{region.rect.w * 100}%"
							style:height="{region.rect.h * 100}%"
						></div>
					{/if}
					<div
						class="textLayer"
						bind:this={textEl}
						style:visibility={textPage === page ? 'visible' : 'hidden'}
					></div>
				</div>
			{/if}
		</div>

		<SelectionPopup {tools} width={stageWidth} height={stageHeight} />
		<div class="visit-slot"><VisitBanner {itemId} onkeep={keepHere} /></div>
		{#if tools.message && !tools.open}
			<p class="toast" role="status">{tools.message}</p>
		{/if}

		{#if searching}
			<aside class="panel" aria-label={t('web.reader.search')} hidden={panel !== 'search'}>
				<SearchPanel
					bind:this={searchPanel}
					search={(query, signal) => engine!.search(query, signal)}
					onjump={jumpToHit}
					onclear={() => (flash = [])}
					onclose={closeSearch}
				/>
			</aside>
		{/if}
		{#if panel === 'notes'}
			<aside class="panel" aria-label={t('reader.highlightsBookmarks')}>
				<AnnotationsPanel
					list={tools.store.list}
					loading={tools.store.loading}
					error={tools.store.error}
					exportHref={annotationsExportUrl(workId)}
					empty={t('web.reader.emptyMarks')}
					onjump={jumpToAnnotation}
					onupdate={(a, patch) => void tools.store.update(a.id, patch)}
					ondelete={(a) => void tools.store.remove(a.id)}
				/>
			</aside>
		{/if}
	</div>

	{#if conflict}
		<div class="banner" role="status">
			{t('web.reader.behindPage', {
				page: pdfPageOf(parseLocator(conflict.locator), pages) ?? '?'
			})}
			<button class="btn small" onclick={jumpToConflict}>{t('reader.jumpThere')}</button>
			<button class="btn small secondary" onclick={() => (conflict = null)}>
				{t('reader.stayHere')}
			</button>
		</div>
	{/if}

	<footer class="bar bottom">
		{#if back.place !== null && !visiting(itemId)}
			<ReturnButton place={t('common.pageN', { page: back.place })} onclick={goBackToPlace} />
		{/if}
		<input
			type="range"
			aria-label={t('common.page1')}
			min="1"
			max={Math.max(1, pages)}
			step="1"
			value={page}
			disabled={phase !== 'ready'}
			onchange={(e) => jumpTo(Number((e.currentTarget as HTMLInputElement).value))}
		/>
		<span class="pct">{percent}%</span>
		{#if left}<span class="time-left" data-testid="time-left">{left}</span>{/if}
	</footer>
</div>

{#if noting !== null}
	<NoteDialog
		title={t('web.clippings.savePage')}
		busy={saving}
		error={cropError}
		onsave={(note) => noting && void savePage(noting.page, WHOLE_PAGE, note)}
		onclose={() => (noting = null)}
	>
		<p>{t('common.pageN', { page: noting.page })}</p>
	</NoteDialog>
{/if}

{#if cropping}
	<CropDialog
		src={cropping.src}
		label={t('common.pageN', { page: cropping.page })}
		busy={saving}
		error={cropError}
		onsave={(rect, note) => cropping && void savePage(cropping.page, rect, note)}
		onclose={() => (cropping = null)}
	/>
{/if}

<style>
	.reader {
		position: fixed;
		inset: 0 0 var(--miniplayer-h, 0px) 0;
		z-index: 20;
		display: flex;
		flex-direction: column;
		background: var(--bg);
		color: var(--text);
	}

	.bar {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem 0.75rem;
		padding: 0.4rem clamp(0.6rem, 3vw, 1.25rem);
		background: var(--surface);
		flex: 0 0 auto;
	}

	.bar.top {
		padding-top: calc(0.4rem + env(safe-area-inset-top, 0px));
		border-bottom: 1px solid var(--border);
	}

	.bar.bottom {
		padding-bottom: calc(0.4rem + env(safe-area-inset-bottom, 0px));
		border-top: 1px solid var(--border);
	}

	.back {
		text-decoration: none;
		font-size: 1.4rem;
		line-height: 1;
		padding: 0.2rem 0.5rem;
	}

	.title {
		flex: 1 1 8rem;
		margin: 0;
		font-size: 1rem;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.pager,
	.zoom,
	.actions {
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}

	.page-input {
		width: 3.5rem;
		text-align: center;
		padding: 0.25rem;
	}

	.of,
	.zoom-label {
		font-variant-numeric: tabular-nums;
		color: var(--muted);
		font-size: 0.9rem;
	}

	.zoom-label {
		min-width: 3rem;
		text-align: center;
	}

	[aria-pressed='true'] {
		background: var(--accent);
		color: var(--accent-text);
	}

	.stage {
		position: relative;
		flex: 1 1 auto;
		min-height: 0;
	}

	.sheet {
		position: relative;
	}

	.box {
		position: absolute;
		pointer-events: none;
		/* The page is white: the ink shows through the colour. */
		mix-blend-mode: multiply;
		opacity: 0.45;
	}

	.box.yellow {
		background: var(--highlight-yellow);
	}
	.box.green {
		background: var(--highlight-green);
	}
	.box.blue {
		background: var(--highlight-blue);
	}
	.box.pink {
		background: var(--highlight-pink);
	}
	.box.purple {
		background: var(--highlight-purple);
	}

	.visit-slot {
		position: absolute;
		top: 0.5rem;
		left: 0;
		right: 0;
		z-index: 4;
		pointer-events: none;
	}

	.outline {
		position: absolute;
		z-index: 2;
		pointer-events: none;
		border: 3px solid var(--accent);
		border-radius: 3px;
	}

	.box.found {
		background: var(--highlight-yellow);
		outline: 2px solid var(--focus);
	}

	/* The text layer of pdf.js: the page's words, transparent, where they are drawn. These are the
	   rules of its pdf_viewer.css that positioning and selecting need. */
	.textLayer {
		position: absolute;
		inset: 0;
		overflow: clip;
		line-height: 1;
		text-align: initial;
		transform-origin: 0 0;
		-webkit-text-size-adjust: none;
		text-size-adjust: none;
		forced-color-adjust: none;
		--min-font-size: 1;
		--text-scale-factor: calc(var(--total-scale-factor) * var(--min-font-size));
		--min-font-size-inv: calc(1 / var(--min-font-size));
	}

	.textLayer :global(span),
	.textLayer :global(br) {
		position: absolute;
		color: transparent;
		white-space: pre;
		cursor: text;
		transform-origin: 0% 0%;
		-webkit-user-select: text;
		user-select: text;
	}

	.textLayer > :global(:not(.markedContent)),
	.textLayer :global(.markedContent span:not(.markedContent)) {
		z-index: 1;
		--font-height: 0;
		--scale-x: 1;
		--rotate: 0deg;
		font-size: calc(var(--text-scale-factor) * var(--font-height));
		transform: rotate(var(--rotate)) scaleX(var(--scale-x)) scale(var(--min-font-size-inv));
	}

	.textLayer :global(.markedContent) {
		display: contents;
	}

	.textLayer :global(::selection) {
		background: color-mix(in srgb, var(--accent) 30%, transparent);
		color: transparent;
	}

	.textLayer:global([data-main-rotation='90']) {
		transform: rotate(90deg) translateY(-100%);
	}
	.textLayer:global([data-main-rotation='180']) {
		transform: rotate(180deg) translate(-100%, -100%);
	}
	.textLayer:global([data-main-rotation='270']) {
		transform: rotate(270deg) translateX(-100%);
	}

	.panel {
		position: absolute;
		top: 0;
		right: 0;
		bottom: 0;
		width: min(22rem, 100%);
		overflow-y: auto;
		padding: 0.75rem 1rem;
		background: var(--surface);
		border-left: 1px solid var(--border);
		box-shadow: var(--shadow-lg);
		z-index: 3;
	}

	.panel[hidden] {
		display: none;
	}

	.toast {
		position: absolute;
		left: 50%;
		bottom: 1rem;
		transform: translateX(-50%);
		margin: 0;
		padding: 0.4rem 0.8rem;
		border-radius: var(--radius-sm);
		background: var(--surface-raised);
		border: 1px solid var(--border);
		box-shadow: var(--shadow-md);
	}

	.scroller {
		position: absolute;
		inset: 0;
		overflow: auto;
		display: grid;
		justify-content: safe center;
		align-content: safe center;
		padding: 0.75rem;
		background: color-mix(in srgb, var(--bg) 85%, var(--text));
		touch-action: pan-x pan-y pinch-zoom;
	}

	canvas {
		display: block;
		/* A PDF page is white paper in every theme. */
		background: #fff;
		box-shadow: 0 2px 12px rgb(var(--shadow-color) / 0.25);
	}

	canvas.busy {
		opacity: 0.85;
	}

	.center {
		display: grid;
		justify-items: center;
		gap: 0.75rem;
		margin: auto;
		padding: 1rem;
		text-align: center;
	}

	.banner {
		position: absolute;
		left: 50%;
		bottom: 3.5rem;
		transform: translateX(-50%);
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		justify-content: center;
		max-width: calc(100% - 2rem);
		padding: 0.5rem 0.9rem;
		border-radius: 10px;
		background: var(--surface);
		border: 1px solid var(--border);
		box-shadow: var(--shadow-lg);
	}

	.bottom input {
		flex: 1;
		min-width: 0;
		accent-color: var(--accent);
	}

	.bar.bottom {
		flex-wrap: wrap;
	}

	.time-left {
		flex-basis: 100%;
		text-align: center;
		font-size: 0.75rem;
		opacity: 0.8;
	}

	.pct {
		min-width: 3rem;
		text-align: right;
		font-variant-numeric: tabular-nums;
		font-size: 0.85rem;
	}
</style>
