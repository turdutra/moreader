<script lang="ts" module>
	import { PreloadCache } from '../reader/comic';

	// The first images of the next volume, got while this one is ending. Kept outside the component, which is gone when "Next" is followed: an image nothing refers to
	// can be dropped, and its download with it.
	const nextImages = new PreloadCache<HTMLImageElement>(2, (url) => {
		const image = new Image();
		image.src = url;
		return image;
	});
</script>

<script lang="ts">
	import { t } from '../i18n/index.svelte';
	// The comic and manga reader (ADR 0012): single page, double page spread and webtoon modes,
	// left-to-right or right-to-left, with fit, zoom, a page slider and thumbnails. Pages are
	// images served one at a time by the server. The logic is in lib/reader/comic.ts (tested).
	import { onMount, tick, untrack } from 'svelte';
	import {
		getPages,
		hidePage,
		pageUrl,
		showPage,
		type ComicPage,
		type PageChange,
		type ReadingDirection
	} from '../api/comics';
	import {
		createBookmark,
		deleteBookmark,
		listBookmarks,
		updateBookmark,
		type Bookmark
	} from '../api/organise';
	import type { ProgressInfo } from '../api/progress';
	import {
		bookmarkOnPage,
		sortBookmarks,
		withBookmark,
		withoutBookmark
	} from '../organise/bookmarks';
	import { organisationOn } from '../organise/folders.svelte';
	import { errorMessage } from '../format';
	import type { ClippingEntry, ClippingRect } from '../api/journal';
	import { pageClipping, spotOf, type Spot } from '../journal/clippings';
	import { longPress } from '../journal/longPress';
	import { WHOLE_PAGE, containBox } from '../journal/rect';
	import { clippingDialogOpen, clippingId } from '../journal/dialogs';
	import { saved, saveClipping } from '../journal/saved.svelte';
	import {
		aspectRatioOf,
		clampZoom,
		comicKeyAction,
		comicLocator,
		BRIGHTNESS_MAX,
		BRIGHTNESS_MIN,
		comicStartIndex,
		effectiveDirection,
		effectiveMode,
		halfOf,
		isLandscape,
		loadComicSettings,
		normalizeComicSettings,
		pinchZoom,
		preloadPages,
		requestWidth,
		saveComicSettings,
		saveDefaultComicSettings,
		screenOrder,
		settingsScope,
		spreadIndexOf,
		stepSpread,
		stepZoom,
		swipeAction,
		wheelZoom,
		type ComicAction,
		type ComicSettings
	} from '../reader/comic';
	import {
		nextInOrder,
		ordinal,
		readingOrder,
		spreadsOf,
		storedPlace,
		unhidden
	} from '../reader/hiddenPages';
	import { session } from '../session.svelte';
	import {
		END_PAGES,
		WHOLE,
		fitView,
		halfBox,
		isInSecondHalf,
		isWhole,
		isWide,
		mayFetchAhead,
		pageLooks,
		toShown,
		toneFilter,
		type PageBox,
		type PageLook
	} from '../reader/pageView';
	import { actionForTap } from '../reader/pageActions';
	import { openPages, preparePages } from '../reader/pageList';
	import { browserStorage, pace, showTimeLeft, timeLeft } from '../reading/pace';
	import { createReadingTimer } from '../reading/timer';
	import { createProgressSaver, nowSeconds, type ProgressSaver } from '../reader/progressSaver';
	import { endVisit, leaveItem, startLook, startVisit, visiting } from '../reader/visit.svelte';
	import ComicThumbs from './ComicThumbs.svelte';
	import ComicWebtoon from './ComicWebtoon.svelte';
	import Modal from './Modal.svelte';
	import CropDialog from './CropDialog.svelte';
	import NoteDialog from './NoteDialog.svelte';
	import Menu from './Menu.svelte';
	import ReaderClippings from './ReaderClippings.svelte';
	import VisitBanner from './VisitBanner.svelte';

	interface Props {
		itemId: number;
		title: string;
		/** Link back to the book's page. */
		backHref: string;
		initial: ProgressInfo | null;
		workId: number;
		/** The pages, when they were asked for before the reader was there. */
		listing?: Promise<ComicPage[]> | null;
		seriesId?: number | null;
		/** What the work says (`reading_direction`); the reader can override it. */
		direction?: ReadingDirection | null;
		/** The next volume or chapter of the series, if there is one (link already resolved). */
		next?: { href: string; label: string; itemId?: number } | null;
		/** The series page, if the work belongs to a series. */
		seriesHref?: string | null;
		/** Opened from a clipping: its page instead of the saved position. */
		spot?: Spot | null;
		/** "Just look" (ADR 0039): nothing is kept until "Keep this place". */
		look?: boolean;
	}

	let {
		itemId,
		title,
		backHref,
		initial,
		workId,
		listing = null,
		seriesId = null,
		direction: workDirection = null,
		next = null,
		seriesHref = null,
		spot = null,
		look: justLook = false
	}: Props = $props();

	// Before anything can be saved or timed.
	if (untrack(() => justLook && !spot)) startLook(untrack(() => itemId));

	function storage(): Storage | null {
		try {
			return typeof localStorage === 'undefined' ? null : localStorage;
		} catch {
			return null;
		}
	}

	const scope = untrack(() => settingsScope(workId, seriesId));

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let failure = $state<string | null>(null);
	let pages = $state.raw<ComicPage[]>([]);
	let settings = $state<ComicSettings>(
		untrack(() => loadComicSettings(storage(), scope, workDirection))
	);
	/** In a page read in halves, the half on screen (0 or 1, in reading order). */
	let half = $state(0);
	/** What was seen on small copies of pages: their borders and shapes. */
	let looks = $state.raw<Record<number, PageLook>>({});
	/** "Use for all comics" was pressed and nothing changed since. */
	let usedForAll = $state(false);
	/** The page (0-based) the reader is at; in a spread, its first page. */
	let pos = $state(0);
	/** A hidden page that was asked for (a bookmark, a clipping) and is on screen all the same. */
	let peek = $state<number | null>(null);
	let zoom = $state(1);
	let chrome = $state(true);
	let panel = $state<'none' | 'pages' | 'settings' | 'bookmarks'>('none');
	let ended = $state(false);
	let conflict = $state<ProgressInfo | null>(null);
	let reducedMotion = $state(false);
	let stageW = $state(0);
	let stageH = $state(0);
	let failedPages = $state<Record<number, true>>({});
	let retryTick = $state(0);
	let natural = $state<Record<number, number>>({});
	let naturalHeight = $state<Record<number, number>>({});
	// Bookmarks (ADR 0014): only on a server that has them.
	let bookmarks = $state<Bookmark[]>([]);
	let bookmarkBusy = $state(false);
	let bookmarkError = $state<string | null>(null);

	let pager: HTMLElement | undefined = $state();
	let panelEl: HTMLElement | undefined = $state();
	let endEl: HTMLElement | undefined = $state();
	let webtoon: ComicWebtoon | undefined = $state();
	let saver: ProgressSaver | null = null;
	let panelTrigger: HTMLElement | null = null;
	// Positions are not saved until the reader acts: opening must not overwrite the saved one.
	let tracking = false;
	let suppressClick = false;

	const bookmarksOn = $derived(organisationOn());
	const count = $derived(pages.length);
	/** The pages that are turned through (ADR 0039 slice 13): the hidden ones are left out. */
	const order = $derived(readingOrder(pages, settings.showHidden, peek));
	const anyHidden = $derived(pages.some((p) => p.hidden));
	const mode = $derived(effectiveMode(settings.mode, workDirection, stageW, stageH));
	const dir = $derived(effectiveDirection(settings.direction, workDirection));
	const rtl = $derived(dir === 'rtl');
	// Borders stay in a webtoon, whose pages are one strip; halves are for one page at a time.
	const cutting = $derived(settings.cutMargins && mode !== 'webtoon');
	const splitting = $derived(settings.splitWide && mode === 'single');
	const tone = $derived(toneFilter(settings.brightness, settings.warmth, settings.grey));
	const spreads = $derived(
		spreadsOf(order, {
			double: mode === 'double',
			coverAlone: settings.coverAlone,
			isWide: (i) => isLandscape(pages[i]),
			split: (i) => splitting && isWide(shapeOf(i))
		})
	);
	const first = $derived(spreadIndexOf(spreads, pos));
	const cur = $derived(half === 1 && halfOf(spreads, first) === 0 ? first + 1 : first);
	/** 0 or 1 when the page on screen is read in halves. */
	const shownHalf = $derived(halfOf(spreads, cur));
	const shown = $derived(mode === 'webtoon' ? [pos] : (spreads[cur] ?? []));
	const shownOrdered = $derived(screenOrder(shown, dir));
	/** The page number (1-based) saved and shown: the last page on screen. */
	const shownPage = $derived((shown[shown.length - 1] ?? pos) + 1);
	/** What is saved for it: a page that is not hidden. */
	const place = $derived(storedPlace(pages, shownPage - 1));
	/** Pages still to come, hidden ones not among them. */
	const pagesLeft = $derived.by(() => {
		const kept = unhidden(pages);
		return kept.length - ordinal(kept, shownPage - 1);
	});
	/** The number of the last page there is to turn to: what the place is counted up to. */
	const lastNumber = $derived((order[order.length - 1] ?? 0) + 1);
	const currentMark = $derived(bookmarkOnPage(bookmarks, shownPage));
	const dpr = $derived(typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1);
	const imgWidth = $derived(
		requestWidth({
			fit: settings.fit,
			viewportWidth: stageW,
			viewportHeight: stageH,
			dpr,
			across: mode === 'double' ? 2 : 1,
			zoom: Math.ceil(zoom * 2) / 2,
			aspect: pageAspect(pages[shown[0] ?? 0]),
			halves: splitting && isWide(pageAspect(pages[shown[0] ?? 0])) ? 2 : 1
		})
	);
	/** What the page's image is shown as (new image element): the spread, and the half of a page. */
	const screenKey = $derived(`${shown.join('-')}:${shownHalf ?? ''}`);

	// --- time spent reading and time left (ADR 0039) ---
	const timer = createReadingTimer(
		untrack(() => itemId),
		'comic',
		() => (paces += 1)
	);
	const withTimeLeft = showTimeLeft(browserStorage());
	let paces = $state(0);
	/** The page being left was turned, not jumped from. */
	let turning = false;
	const left = $derived.by(() => {
		void paces;
		if (!withTimeLeft || phase !== 'ready') return null;
		return timeLeft(pace(browserStorage(), 'comic'), null, pagesLeft);
	});
	$effect(() => {
		const id = shown.join('-');
		const across = shown.length;
		// Also between the halves of a split page, so that `turning` is used up by the turn it was for.
		void screenKey;
		void visiting(itemId);
		if (phase !== 'ready') return;
		untrack(() => timer.page({ id, words: null, pages: across }, turning));
		turning = false;
	});

	// --- clippings (ADR 0023) ---
	/** The page (0-based) whose region is being chosen. */
	let cropping = $state.raw<{ page: number } | null>(null);
	let saving = $state(false);
	let cropError = $state<string | null>(null);
	/** The region of the clipping that was opened. */
	let region = $state.raw<{ page: number; rect: ClippingRect } | null>(
		untrack(() => (spot?.rect && spot.page !== null ? { page: spot.page, rect: spot.rect } : null))
	);
	/** Where its outline is, inside the spread. */
	let outline = $state.raw<{ left: number; top: number; width: number; height: number } | null>(
		null
	);

	async function savePage(index: number, rect: ClippingRect, note = '') {
		// The dialog this is sent from: only that one is closed or told.
		const sent = noting ?? cropping;
		const current = () => sent !== null && sent === (noting ?? cropping);
		saving = true;
		cropError = null;
		const body = pageClipping(index, rect, note);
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

	/** One "Save page" and "Save region" per page on screen. */
	const saveItems = $derived(
		shown.flatMap((i) => [
			{
				id: `page:${i}`,
				label:
					shown.length > 1
						? t('web.clippings.savePageN', { page: i + 1 })
						: t('web.clippings.savePage')
			},
			{
				id: `region:${i}`,
				label:
					shown.length > 1
						? t('web.clippings.saveRegionN', { page: i + 1 })
						: t('web.clippings.saveRegionMenu')
			}
		])
	);

	function chooseSave(id: string) {
		const [what, at] = id.split(':');
		if (what === 'hide') void askToHide(Number(at));
		else if (what === 'show') void setHidden(Number(at), false);
		else if (what === 'page') {
			cropError = null;
			noting = { page: Number(at), id: clippingId() };
		} else openCrop(Number(at));
	}

	function openCrop(index: number) {
		cropError = null;
		cropping = { page: index };
	}

	/** A finger held on a page opens the crop frame for it. */
	function hold(index: number) {
		suppressClicks();
		touchStart = null;
		openCrop(index);
	}

	/** Go back to a saved page without it counting as reading. */
	function returnTo(index: number) {
		region = null;
		goTo(index);
		tracking = false;
	}

	function jumpToClipping(c: ClippingEntry) {
		const at = spotOf(c);
		if (at.page === null) return;
		if (!visiting(itemId)) {
			void saver?.flush();
			const from = pos;
			startVisit(itemId, () => returnTo(from));
		}
		region = at.rect ? { page: at.page, rect: at.rect } : null;
		openPage(at.page);
		half = halfFor(at.page, at.rect ?? undefined);
	}

	/** Keep the outline over the region while the image changes size. */
	function outlined(index: number) {
		return (node: HTMLImageElement) => {
			const wanted = region;
			if (!wanted || wanted.page !== index) return;
			const place = () => {
				const drawn = containBox(
					{ width: node.offsetWidth, height: node.offsetHeight },
					node.naturalWidth,
					node.naturalHeight
				);
				outline = {
					left: node.offsetLeft + drawn.left + wanted.rect.x * drawn.width,
					top: node.offsetTop + drawn.top + wanted.rect.y * drawn.height,
					width: wanted.rect.w * drawn.width,
					height: wanted.rect.h * drawn.height
				};
			};
			const observer =
				typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => place());
			observer?.observe(node);
			node.addEventListener('load', place);
			place();
			return () => {
				observer?.disconnect();
				node.removeEventListener('load', place);
				outline = null;
			};
		};
	}

	function pageAspect(page: ComicPage | undefined): number | undefined {
		return page?.width && page?.height ? page.width / page.height : undefined;
	}

	function update(patch: Partial<ComicSettings>) {
		settings = normalizeComicSettings({ ...settings, ...patch });
		usedForAll = false;
		saveComicSettings(storage(), scope, $state.snapshot(settings));
	}

	function useForAll() {
		saveDefaultComicSettings(storage(), $state.snapshot(settings));
		usedForAll = true;
	}

	/** Width over height of a page: what the server said, else what was seen. */
	function shapeOf(i: number): number | undefined {
		const said = pageAspect(pages[i]);
		if (said !== undefined) return said;
		if (natural[i] && naturalHeight[i]) return natural[i] / naturalHeight[i];
		return looks[i]?.aspect;
	}

	/** The part of page `i` that is on screen. */
	function viewOf(i: number): PageBox {
		const content = (cutting && looks[i]?.content) || WHOLE;
		return shownHalf === null ? content : halfBox(content, shownHalf === 1, rtl);
	}

	/** Look at a page when something depends on it: its borders, or a shape nobody has told. */
	function look(i: number, width: number | undefined) {
		const page = pages[i];
		if (!page || looks[i] || !(cutting || (splitting && pageAspect(page) === undefined))) return;
		void pageLooks
			.get(`${itemId}:${page.index}`, pageUrl(itemId, page.index, width))
			.then((seen) => {
				if (seen) looks = { ...looks, [i]: seen };
			});
	}

	/** The wrapper of a page image when borders or halves are wanted; `display: contents` until known. */
	function viewBox(i: number): { width: number; height: number; view: PageBox } | null {
		const aspect = shapeOf(i);
		const view = viewOf(i);
		if (aspect === undefined || isWhole(view)) return null;
		const size = fitView(
			settings.fit,
			stageW,
			stageH,
			mode === 'double' ? 2 : 1,
			zoom,
			(aspect * view.w) / view.h,
			(pages[i].width ?? natural[i] ?? 0) * view.w
		);
		return size.width > 0 ? { ...size, view } : null;
	}

	/** The outline of the opened clipping on the part of the page that is shown. */
	function outlineOn(i: number, view: PageBox): PageBox | null {
		return region?.page === i ? toShown(region.rect, view) : null;
	}

	/** The half of the page a clipping's region is in, when the page is read in halves. */
	function halfFor(index: number, rect: ClippingRect | undefined): number {
		const secondHalf =
			rect && isInSecondHalf(rect, (cutting && looks[index]?.content) || WHOLE, rtl);
		return splitting && isWide(shapeOf(index)) && secondHalf ? 1 : 0;
	}

	// Near the end the next volume is got ready, at most once.
	$effect(() => {
		const id = next?.itemId;
		if (phase !== 'ready' || id === undefined || count === 0 || pagesLeft > END_PAGES) return;
		untrack(() => void prepareNext(id));
	});

	async function prepareNext(id: number) {
		const may = mayFetchAhead(typeof navigator === 'undefined' ? undefined : navigator);
		const list = await preparePages(id, may);
		if (!list) return;
		for (const page of unhidden(list)
			.slice(0, 2)
			.map((i) => list[i])) {
			const aspect = pageAspect(page);
			nextImages.add(
				pageUrl(
					id,
					page.index,
					requestWidth({
						fit: settings.fit,
						viewportWidth: stageW,
						viewportHeight: stageH,
						dpr,
						across: mode === 'double' ? 2 : 1,
						zoom: 1,
						aspect,
						halves: splitting && isWide(aspect) ? 2 : 1
					})
				)
			);
		}
	}

	/** "Keep this place" after "Just look". */
	function keepHere() {
		tracking = true;
		const total = count;
		if (phase !== 'ready' || total === 0) return;
		saver?.save({
			locator: comicLocator(place.page + 1, total),
			percent: place.percent,
			updated_at: nowSeconds()
		});
		void saver?.flush();
	}

	// Save the position when it changes, once the reader has acted.
	$effect(() => {
		const { page, percent } = place;
		const total = count;
		if (!tracking || phase !== 'ready' || total === 0) return;
		untrack(() =>
			saver?.save({
				locator: comicLocator(page + 1, total),
				percent,
				updated_at: nowSeconds()
			})
		);
	});

	// A new page starts at the top, unzoomed.
	$effect(() => {
		void screenKey;
		void mode;
		untrack(() => {
			zoom = 1;
			pager?.scrollTo({ top: 0, left: 0 });
		});
	});

	// Fetch the next pages while this one is read (same width, so the cache is hit).
	const preloaded = new PreloadCache<HTMLImageElement>(16, (url) => {
		const image = new Image();
		image.decoding = 'async';
		image.src = url;
		return image;
	});
	$effect(() => {
		if (phase !== 'ready' || mode === 'webtoon' || stageW === 0) return;
		const width = imgWidth;
		// First what is on screen: six heavy pages at once would share the line with it.
		if (shown.some((i) => !natural[i] && !failedPages[i])) return;
		for (const p of preloadPages(spreads, cur)) {
			const page = pages[p];
			if (!page) continue;
			preloaded.add(pageUrl(itemId, page.index, width));
			// A neighbour is ready to be shown as it will be shown: borders and halves are known.
			untrack(() => look(p, width));
		}
	});

	/** To page `index`, or the next one there is to read. */
	function goTo(index: number) {
		tracking = true;
		ended = false;
		half = 0;
		peek = null;
		pos = nextInOrder(order, Math.min(Math.max(0, index), Math.max(0, count - 1)));
		if (mode === 'webtoon') webtoon?.scrollToPage(order.indexOf(pos), true);
	}

	/** To a page that was asked for by name (a bookmark, a clipping): also when it is hidden. */
	function openPage(index: number) {
		goTo(index);
		if (!pages[index]?.hidden || settings.showHidden) return;
		peek = index;
		pos = index;
		if (mode === 'webtoon')
			void tick().then(() => webtoon?.scrollToPage(order.indexOf(index), false));
	}

	// The page it is at went away (hidden just now, or no longer shown): the next one.
	$effect(() => {
		if (phase !== 'ready' || order.includes(pos)) return;
		untrack(() => {
			half = 0;
			pos = nextInOrder(order, pos);
		});
	});

	// --- hiding pages (ADR 0039 slice 13) ---
	const mayHide = $derived(session.user?.can_identify === true);
	/** The page asked about, and what hiding it concerns. */
	let asking = $state.raw<{ index: number; change: PageChange } | null>(null);
	/** The page that was just hidden, to take it back. */
	let undo = $state<number | null>(null);
	let hideBusy = $state(false);
	let hideError = $state<string | null>(null);

	async function askToHide(index: number) {
		hideError = null;
		undo = null;
		try {
			asking = { index, change: await hidePage(itemId, index, true) };
		} catch (e) {
			hideError = errorMessage(e);
		}
	}

	/** Hide or show page `index`, and read the list again. */
	async function setHidden(index: number, hidden: boolean) {
		if (hideBusy) return;
		hideBusy = true;
		hideError = null;
		try {
			await (hidden ? hidePage(itemId, index) : showPage(itemId, index));
			const list = await getPages(itemId);
			if (peek === index) peek = null;
			pages = list;
			asking = null;
			undo = hidden ? index : null;
		} catch (e) {
			asking = null;
			hideError = errorMessage(e);
		} finally {
			hideBusy = false;
		}
	}

	function act(action: ComicAction) {
		if (action === 'toggle-chrome') {
			chrome = !chrome;
			if (!chrome) panel = 'none';
			return;
		}
		tracking = true;
		if (mode === 'webtoon') {
			// Next and previous end a visit when the page really changes (onWebtoonTurn).
			if (action === 'first') goTo(0);
			else if (action === 'last') goTo(count - 1);
			else webtoon?.scrollScreen(action === 'next' ? 1 : -1);
			return;
		}
		if (action === 'first') return goTo(0);
		if (action === 'last') return goTo(count - 1);
		if (ended) {
			// Back from the end card to the last page; forward stays on it.
			if (action === 'prev') ended = false;
			return;
		}
		const step = stepSpread(cur, spreads.length, action);
		if (step.edge === 'end') ended = true;
		else if (step.edge === null) {
			// A page turn: the user reads on from here.
			turning = true;
			endVisit(itemId);
			pos = spreads[step.index][0];
			half = halfOf(spreads, step.index) === 1 ? 1 : 0;
			// Turned away from the hidden page that was asked for: it is skipped again.
			if (peek !== null && !spreads[step.index].includes(peek)) peek = null;
		}
	}

	function onKeydown(event: KeyboardEvent) {
		const target = event.target as HTMLElement | null;
		// A clipping dialog has its own keys, wherever the focus fell.
		if (clippingDialogOpen()) return;
		// Also from a switch or slider of the panel.
		if (event.key === 'Escape') {
			closePanel();
			return;
		}
		if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return;
		// Space on a focused button presses it; it must not also turn the page.
		if (event.key === ' ' && target?.closest('button, a')) return;
		if (event.ctrlKey || event.metaKey || event.altKey) return;
		if ((event.key === 'b' || event.key === 'B') && bookmarksOn && phase === 'ready') {
			event.preventDefault();
			void toggleBookmark();
			return;
		}
		if (mode !== 'webtoon' && phase === 'ready') {
			if (event.key === '+' || event.key === '=') return void (zoom = stepZoom(zoom, 1));
			if (event.key === '-') return void (zoom = stepZoom(zoom, -1));
			if (event.key === '0') return void (zoom = 1);
		}
		const action = comicKeyAction(event.key, {
			rtl,
			webtoon: mode === 'webtoon',
			shift: event.shiftKey
		});
		if (action && phase === 'ready') {
			event.preventDefault();
			act(action);
		}
	}

	// --- gestures on the page area ---
	let touchStart: { x: number; y: number } | null = null;
	let pinch: { distance: number; zoom: number } | null = null;

	function distance(touches: TouchList): number {
		return Math.hypot(
			touches[0].clientX - touches[1].clientX,
			touches[0].clientY - touches[1].clientY
		);
	}

	function onTouchStart(event: TouchEvent) {
		tracking = true;
		if (event.touches.length === 2) {
			pinch = { distance: distance(event.touches), zoom };
			touchStart = null;
		} else if (event.touches.length === 1) {
			touchStart = { x: event.touches[0].clientX, y: event.touches[0].clientY };
		}
	}

	function onTouchMove(event: TouchEvent) {
		if (pinch && event.touches.length === 2) {
			zoom = pinchZoom(pinch.zoom, pinch.distance, distance(event.touches));
			suppressClicks();
		}
	}

	function onTouchEnd(event: TouchEvent) {
		if (pinch) {
			if (event.touches.length < 2) pinch = null;
			touchStart = null;
			return;
		}
		const start = touchStart;
		touchStart = null;
		if (!start || event.changedTouches.length !== 1 || zoom > 1.05) return;
		const t = event.changedTouches[0];
		const action = swipeAction(t.clientX - start.x, t.clientY - start.y, rtl);
		if (action) {
			suppressClicks();
			act(action);
		}
	}

	function suppressClicks() {
		suppressClick = true;
		setTimeout(() => (suppressClick = false), 400);
	}

	function onPagerClick(event: MouseEvent) {
		if (suppressClick || !pager) return;
		if ((event.target as HTMLElement).closest('a, button')) return;
		const rect = pager.getBoundingClientRect();
		act(actionForTap(event.clientX - rect.left, rect.width, rtl));
	}

	// Ctrl + wheel (and a trackpad pinch, which browsers send the same way) zooms the page.
	$effect(() => {
		const el = pager;
		if (!el) return;
		const onWheel = (event: WheelEvent) => {
			if (!event.ctrlKey) return;
			event.preventDefault();
			zoom = wheelZoom(zoom, event.deltaY);
		};
		el.addEventListener('wheel', onWheel, { passive: false });
		return () => el.removeEventListener('wheel', onWheel);
	});

	// --- panels and focus ---
	function togglePanel(name: 'pages' | 'settings' | 'bookmarks', event: Event) {
		if (panel === name) return closePanel();
		panelTrigger = event.currentTarget as HTMLElement;
		panel = name;
		void tick().then(() => panelEl?.querySelector<HTMLElement>('button, input')?.focus());
	}

	function closePanel() {
		if (panel === 'none') return;
		panel = 'none';
		panelTrigger?.focus();
		panelTrigger = null;
	}

	$effect(() => {
		if (ended) void tick().then(() => endEl?.querySelector<HTMLElement>('a, button')?.focus());
	});

	function jumpToConflict() {
		const current = conflict;
		conflict = null;
		if (!current) return;
		const index = comicStartIndex(current.locator, count);
		if (index === null) return;
		tracking = false;
		goTo(index);
		tracking = false;
		// The user chose their newer position: whatever was being looked at is left.
		endVisit(itemId);
		setTimeout(() => (tracking = true), 400);
	}

	async function toggleBookmark() {
		if (bookmarkBusy || phase !== 'ready') return;
		bookmarkBusy = true;
		bookmarkError = null;
		try {
			const existing = currentMark;
			if (existing) {
				await deleteBookmark(existing.id);
				bookmarks = withoutBookmark(bookmarks, existing.id);
			} else {
				const made = await createBookmark(itemId, { page: shownPage });
				bookmarks = withBookmark(bookmarks, made);
			}
		} catch (e) {
			bookmarkError = errorMessage(e);
		} finally {
			bookmarkBusy = false;
		}
	}

	async function removeBookmark(mark: Bookmark) {
		bookmarkError = null;
		try {
			await deleteBookmark(mark.id);
			bookmarks = withoutBookmark(bookmarks, mark.id);
		} catch (e) {
			bookmarkError = errorMessage(e);
		}
	}

	async function saveNote(mark: Bookmark, text: string) {
		const note = text.trim();
		if (note === (mark.note ?? '')) return;
		bookmarkError = null;
		try {
			const updated = await updateBookmark(mark.id, { note: note === '' ? null : note });
			bookmarks = bookmarks.map((b) => (b.id === mark.id ? { ...b, ...updated } : b));
		} catch (e) {
			bookmarkError = errorMessage(e);
		}
	}

	function jumpToBookmark(mark: Bookmark) {
		if (typeof mark.page === 'number') openPage(mark.page - 1);
		closePanel();
	}

	onMount(() => {
		const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
		reducedMotion = motion.matches;
		const onMotion = (e: MediaQueryListEvent) => (reducedMotion = e.matches);
		motion.addEventListener('change', onMotion);

		saver = createProgressSaver(itemId, { onStale: (current) => (conflict = current) });
		let current = true;
		if (organisationOn()) {
			// A convenience: when it fails the reader still works, the button just says so.
			listBookmarks(itemId).then(
				(list) => {
					if (current) bookmarks = sortBookmarks(list);
				},
				(e) => {
					if (current) bookmarkError = errorMessage(e);
				}
			);
		}
		void (async () => {
			try {
				const list = await (listing ?? openPages(itemId));
				if (!current) return;
				if (list.length === 0) throw new Error(t('web.comic.noPages'));
				pages = list;
				const linked =
					spot?.page != null ? Math.min(Math.max(0, spot.page), list.length - 1) : null;
				const resume = comicStartIndex(initial?.locator, list.length) ?? 0;
				// A saved place that is hidden now: the next page that is not.
				const start = linked ?? nextInOrder(readingOrder(list, settings.showHidden), resume);
				if (linked !== null && list[linked].hidden) peek = linked;
				// Looking at a clipping does not move the saved position.
				if (linked !== null) startVisit(itemId, () => returnTo(resume));
				pos = start;
				half = linked !== null ? halfFor(linked, region?.rect) : 0;
				phase = 'ready';
				await tick();
				pager?.focus();
			} catch (e) {
				if (!current) return;
				failure = errorMessage(e);
				phase = 'error';
			}
		})();

		return () => {
			current = false;
			motion.removeEventListener('change', onMotion);
			saver?.dispose();
			timer.dispose();
			leaveItem(itemId);
			preloaded.clear();
		};
	});

	/** In a webtoon, `pos` follows the scroll; the first report after opening is not a read. */
	function onWebtoonPage(at: number) {
		pos = order[at] ?? pos;
	}

	function onImage(i: number, event: Event) {
		const image = event.currentTarget as HTMLImageElement;
		natural[i] = image.naturalWidth;
		naturalHeight[i] = image.naturalHeight;
		look(i, imgWidth);
	}

	function naturalWidth(page: ComicPage, index: number): string | null {
		const w = page.width ?? natural[index];
		return w ? `${Math.round(w * zoom)}px` : null;
	}

	const where = $derived(
		count > 0 ? t('common.pageOf', { page: shownPage, total: lastNumber }) : ''
	);
	const percentText = $derived(count > 0 ? `${shownPage} / ${lastNumber}` : '');
	/** One entry per page on screen, but the cover. */
	const hideItems = $derived(
		(mayHide ? shown : [])
			.filter((i) => i > 0)
			.map((i) => {
				const one = shown.length === 1;
				if (pages[i]?.hidden)
					return {
						id: `show:${i}`,
						label: one ? t('common.showPageAgain') : t('common.showPageAgainN', { page: i + 1 })
					};
				return {
					id: `hide:${i}`,
					label: one ? t('common.hidePage') : t('common.hidePageN', { page: i + 1 })
				};
			})
	);
	/** Pages on screen now (0-based), for the thumbnail strip. */
	const onScreen = $derived(shown);
	const workDirectionText = $derived(
		t(
			workDirection === 'rtl'
				? 'web.comic.readsRtl'
				: workDirection === 'webtoon'
					? 'web.comic.readsWebtoon'
					: 'web.comic.readsLtr'
		)
	);
</script>

<svelte:window onkeydown={onKeydown} />

<div class="reader" data-testid="comic-reader" data-mode={mode} data-direction={dir}>
	<header class="bar top" hidden={!chrome}>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
		<a class="back" href={backHref} aria-label={t('web.reader.backToBook')}>←</a>
		<h1 class="title">{title}</h1>
		{#if bookmarksOn}
			<button
				class="btn mark"
				aria-pressed={currentMark !== null}
				aria-label={currentMark ? t('web.comic.removeHere') : t('web.reader.bookmarkPage')}
				title={t('web.comic.bookmarkTitle')}
				disabled={phase !== 'ready' || bookmarkBusy}
				onclick={toggleBookmark}
				data-testid="bookmark-toggle"
			>
				<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
					<path d="M4 2h8v12l-4-3-4 3z" fill={currentMark ? 'currentColor' : 'none'} />
				</svg>
			</button>
			<button
				class="btn"
				aria-expanded={panel === 'bookmarks'}
				aria-controls="comic-panel"
				disabled={phase !== 'ready'}
				onclick={(e) => togglePanel('bookmarks', e)}
			>
				{bookmarks.length > 0
					? t('web.comic.bookmarksCount', { count: bookmarks.length })
					: t('common.bookmarks')}
			</button>
		{/if}
		<Menu
			label={t('web.clippings.saveMenu')}
			sections={[
				{ id: 'save', items: saveItems },
				{ id: 'page', items: hideItems }
			]}
			onselect={chooseSave}
			disabled={phase !== 'ready' || saving}
			buttonClass="btn"
			end
		>
			{#snippet icon()}<span aria-hidden="true">✂</span>{/snippet}
		</Menu>
		<ReaderClippings {workId} {itemId} onjump={jumpToClipping} />
		<button
			class="btn"
			aria-expanded={panel === 'pages'}
			aria-controls="comic-panel"
			disabled={phase !== 'ready'}
			onclick={(e) => togglePanel('pages', e)}
		>
			{t('web.comic.pagesButton')}
		</button>
		<button
			class="btn"
			aria-expanded={panel === 'settings'}
			aria-controls="comic-panel"
			onclick={(e) => togglePanel('settings', e)}
		>
			{t('common.settingsButton')}
		</button>
	</header>

	<div
		class={['stage', { toned: tone !== null }]}
		style:--tone={tone}
		bind:clientWidth={stageW}
		bind:clientHeight={stageH}
	>
		{#if phase === 'ready' && mode === 'webtoon'}
			{#key order.join()}
				<ComicWebtoon
					bind:this={webtoon}
					{itemId}
					pages={order.map((i) => pages[i])}
					startIndex={order.indexOf(nextInOrder(order, pos))}
					onpage={onWebtoonPage}
					onturn={() => {
						turning = true;
						endVisit(itemId);
					}}
					onhold={(at) => hold(order[at])}
					region={region && { page: order.indexOf(region.page), rect: region.rect }}
					onuser={() => (tracking = true)}
					ontoggle={() => act('toggle-chrome')}
					{reducedMotion}
				>
					{#snippet end()}
						{@render endCard()}
					{/snippet}
				</ComicWebtoon>
			{/key}
		{:else if phase === 'ready'}
			<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
			<div
				class="pager"
				bind:this={pager}
				ontouchstart={onTouchStart}
				ontouchmove={onTouchMove}
				ontouchend={onTouchEnd}
				onclick={onPagerClick}
				role="region"
				aria-label={t('web.comic.page')}
				tabindex="-1"
			>
				{#key `${screenKey}:${retryTick}`}
					<div
						class={[
							'spread',
							`fit-${settings.fit}`,
							{ double: mode === 'double', fade: !reducedMotion }
						]}
						style:--zoom={zoom}
						style:--across={mode === 'double' ? 2 : 1}
					>
						{#each shownOrdered as i (i)}
							{#if failedPages[i]}
								<p class="fail" role="alert">
									{t('web.comic.notLoaded', { page: i + 1 })}
									<button
										class="btn small"
										onclick={() => {
											delete failedPages[i];
											retryTick += 1;
										}}
									>
										{t('common.retry')}
									</button>
								</p>
							{:else if cutting || splitting}
								{const box = $derived(viewBox(i))}
								<div
									class={['view', { sized: box !== null }]}
									style:width={box ? `${box.width}px` : null}
									style:height={box ? `${box.height}px` : null}
								>
									<img
										{@attach longPress({ onhold: () => hold(i) })}
										src={pageUrl(itemId, pages[i].index, imgWidth)}
										alt={t('common.pageN', { page: i + 1 })}
										draggable="false"
										decoding="async"
										style:aspect-ratio={box ? null : aspectRatioOf(pages[i])}
										style:width={box
											? `${100 / box.view.w}%`
											: settings.fit === 'original'
												? naturalWidth(pages[i], i)
												: null}
										style:height={box ? `${100 / box.view.h}%` : null}
										style:left={box ? `${(-box.view.x / box.view.w) * 100}%` : null}
										style:top={box ? `${(-box.view.y / box.view.h) * 100}%` : null}
										onload={(e) => onImage(i, e)}
										onerror={() => (failedPages[i] = true)}
									/>
									{#if box}
										{const mark = $derived(outlineOn(i, box.view))}
										{#if mark}
											<div
												class="outline"
												data-testid="clip-region"
												style:left="{mark.x * 100}%"
												style:top="{mark.y * 100}%"
												style:width="{mark.w * 100}%"
												style:height="{mark.h * 100}%"
											></div>
										{/if}
									{/if}
								</div>
							{:else}
								<img
									{@attach longPress({ onhold: () => hold(i) })}
									{@attach outlined(i)}
									src={pageUrl(itemId, pages[i].index, imgWidth)}
									alt={t('common.pageN', { page: i + 1 })}
									draggable="false"
									decoding="async"
									style:aspect-ratio={aspectRatioOf(pages[i])}
									style:width={settings.fit === 'original' ? naturalWidth(pages[i], i) : null}
									onload={(e) => onImage(i, e)}
									onerror={() => (failedPages[i] = true)}
								/>
							{/if}
						{/each}
						{#if region && outline && shown.includes(region.page) && !(cutting || splitting)}
							<div
								class="outline"
								data-testid="clip-region"
								style:left="{outline.left}px"
								style:top="{outline.top}px"
								style:width="{outline.width}px"
								style:height="{outline.height}px"
							></div>
						{/if}
					</div>
				{/key}
			</div>
			{#if ended}
				<div class="overlay">{@render endCard()}</div>
			{/if}
		{/if}

		{#if phase === 'loading'}
			<p class="center" role="status">{t('web.comic.opening')}</p>
		{:else if phase === 'error'}
			<div class="center" role="alert">
				<p>{failure}</p>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
				<a class="btn" href={backHref}>{t('web.reader.backToBook')}</a>
			</div>
		{/if}

		<div class="visit-slot"><VisitBanner {itemId} onkeep={keepHere} /></div>

		{#if mode !== 'webtoon' && shown.some((i) => pages[i]?.hidden)}
			<span class="hidden-mark" data-testid="hidden-page">{t('common.hiddenPage')}</span>
		{/if}

		{#if hideError}
			<div class="banner" role="alert">
				{hideError}
				<button class="btn small secondary" onclick={() => (hideError = null)}>
					{t('common.close')}
				</button>
			</div>
		{:else if undo !== null}
			<div class="banner" role="status">
				{t('common.pageHidden')}
				<button
					class="btn small"
					disabled={hideBusy}
					onclick={() => undo !== null && void setHidden(undo, false)}
				>
					{t('common.undo')}
				</button>
				<button class="btn small secondary" onclick={() => (undo = null)}>
					{t('common.close')}
				</button>
			</div>
		{/if}

		{#if conflict}
			<div class="banner" role="status">
				{t('web.reader.behind', { percent: Math.round(conflict.percent) })}
				<button class="btn small" onclick={jumpToConflict}>{t('reader.jumpThere')}</button>
				<button class="btn small secondary" onclick={() => (conflict = null)}>
					{t('reader.stayHere')}
				</button>
			</div>
		{/if}

		{#if panel === 'bookmarks'}
			<aside
				class="panel settings"
				id="comic-panel"
				aria-label={t('common.bookmarks')}
				bind:this={panelEl}
				data-testid="bookmarks-panel"
			>
				{#if bookmarkError}<p class="alert" role="alert">{bookmarkError}</p>{/if}
				{#if bookmarks.length === 0}
					<p class="muted small">{t('web.comic.noBookmarks')}</p>
				{:else}
					<ul class="marks">
						{#each bookmarks as mark (mark.id)}
							<li>
								<div class="markrow">
									<button class="btn small" onclick={() => jumpToBookmark(mark)}>
										{t('common.pageN', { page: mark.page ?? '?' })}
									</button>
									<button
										class="btn small secondary"
										aria-label={t('web.comic.removeAt', { page: mark.page ?? '' })}
										onclick={() => removeBookmark(mark)}
									>
										{t('common.removeButton')}
									</button>
								</div>
								<label class="note">
									<span class="visually-hidden">
										{t('web.comic.noteFor', { page: mark.page ?? '' })}
									</span>
									<input
										value={mark.note ?? ''}
										placeholder={t('web.reader.addNote')}
										maxlength="2000"
										onchange={(e) => saveNote(mark, e.currentTarget.value)}
									/>
								</label>
							</li>
						{/each}
					</ul>
				{/if}
			</aside>
		{:else if panel === 'settings'}
			<aside
				class="panel settings"
				id="comic-panel"
				aria-label={t('reader.settings')}
				bind:this={panelEl}
			>
				<div class="group">
					<span class="label" id="lbl-mode">{t('web.reader.layout')}</span>
					<div class="seg" role="group" aria-labelledby="lbl-mode">
						{#each ['auto', 'single', 'double', 'webtoon'] as const as value (value)}
							<button
								aria-pressed={settings.mode === value}
								onclick={() => update({ mode: value })}
							>
								{t(`common.${value}`)}
							</button>
						{/each}
					</div>
				</div>
				<div class="group">
					<span class="label" id="lbl-dir">{t('common.readingDirection')}</span>
					<div class="seg" role="group" aria-labelledby="lbl-dir">
						<button
							aria-pressed={settings.direction === 'auto'}
							onclick={() => update({ direction: 'auto' })}
						>
							{t('common.auto')}
						</button>
						<button
							aria-pressed={settings.direction === 'ltr'}
							onclick={() => update({ direction: 'ltr' })}
						>
							{t('common.leftToRight')}
						</button>
						<button
							aria-pressed={settings.direction === 'rtl'}
							onclick={() => update({ direction: 'rtl' })}
						>
							{t('common.rightToLeft')}
						</button>
					</div>
					{#if settings.direction === 'auto'}
						<span class="label">{t('web.comic.reads', { direction: workDirectionText })}</span>
					{/if}
				</div>
				<div class="group">
					<span class="label" id="lbl-fit">{t('common.fit')}</span>
					<div class="seg" role="group" aria-labelledby="lbl-fit">
						{#each ['width', 'height', 'original'] as const as value (value)}
							<button
								aria-pressed={settings.fit === value}
								disabled={mode === 'webtoon'}
								onclick={() => update({ fit: value })}
							>
								{t(`common.${value}`)}
							</button>
						{/each}
					</div>
				</div>
				{#if mode === 'double'}
					<label class="check">
						<input
							type="checkbox"
							checked={settings.coverAlone}
							onchange={(e) => update({ coverAlone: e.currentTarget.checked })}
						/>
						{t('web.comic.coverAlone')}
					</label>
				{/if}
				{#if mode !== 'webtoon'}
					<div class="group">
						<label class="check">
							<input
								type="checkbox"
								checked={settings.cutMargins}
								onchange={(e) => update({ cutMargins: e.currentTarget.checked })}
							/>
							{t('common.cutMargins')}
						</label>
						<label class="check">
							<input
								type="checkbox"
								checked={settings.splitWide}
								onchange={(e) => update({ splitWide: e.currentTarget.checked })}
							/>
							{t('common.splitWide')}
						</label>
					</div>
				{/if}
				<div class="group">
					<label class="range">
						<span class="label">{t('common.brightness')} {settings.brightness}%</span>
						<input
							type="range"
							min={BRIGHTNESS_MIN}
							max={BRIGHTNESS_MAX}
							step="5"
							value={settings.brightness}
							oninput={(e) => update({ brightness: Number(e.currentTarget.value) })}
						/>
					</label>
					<label class="range">
						<span class="label">{t('common.warmth')} {settings.warmth}%</span>
						<input
							type="range"
							min="0"
							max="100"
							step="5"
							value={settings.warmth}
							oninput={(e) => update({ warmth: Number(e.currentTarget.value) })}
						/>
					</label>
					<label class="check">
						<input
							type="checkbox"
							checked={settings.grey}
							onchange={(e) => update({ grey: e.currentTarget.checked })}
						/>
						{t('common.greyscale')}
					</label>
				</div>
				{#if mode !== 'webtoon'}
					<div class="group">
						<span class="label" id="lbl-zoom">
							{t('web.comic.zoom', { percent: Math.round(zoom * 100) })}
						</span>
						<div class="seg" role="group" aria-labelledby="lbl-zoom">
							<button
								aria-label={t('web.reader.zoomOut')}
								disabled={zoom <= 1}
								onclick={() => (zoom = stepZoom(zoom, -1))}
							>
								−
							</button>
							<button
								aria-label={t('web.comic.resetZoom')}
								disabled={zoom === 1}
								onclick={() => (zoom = clampZoom(1))}
							>
								1:1
							</button>
							<button
								aria-label={t('web.reader.zoomIn')}
								onclick={() => (zoom = stepZoom(zoom, 1))}
							>
								+
							</button>
						</div>
					</div>
				{/if}
				{#if anyHidden}
					<label class="check">
						<input
							type="checkbox"
							checked={settings.showHidden}
							onchange={(e) => update({ showHidden: e.currentTarget.checked })}
						/>
						{t('common.showHiddenPages')}
					</label>
				{/if}
				<button class="btn small secondary" disabled={usedForAll} onclick={useForAll}>
					{usedForAll ? t('common.usedForAllComics') : t('common.useForAllComics')}
				</button>
				<p class="muted small">{t('web.comic.keys')}</p>
			</aside>
		{/if}
	</div>

	{#if panel === 'pages' && phase === 'ready'}
		<div id="comic-panel" bind:this={panelEl}>
			<ComicThumbs
				{itemId}
				pages={order.map((i) => pages[i])}
				current={onScreen}
				{rtl}
				{reducedMotion}
				onselect={(i) => openPage(i)}
			/>
		</div>
	{/if}

	<footer class="bar bottom" hidden={!chrome}>
		{#snippet stepButton(action: 'prev' | 'next')}
			<button
				class="btn step"
				aria-label={action === 'next' ? t('common.nextPage') : t('common.previousPage')}
				disabled={phase !== 'ready'}
				onclick={() => act(action)}
			>
				{(action === 'next') !== rtl ? '›' : '‹'}
			</button>
		{/snippet}
		{@render stepButton(rtl ? 'next' : 'prev')}
		<input
			type="range"
			aria-label={t('common.page1')}
			aria-valuetext={where}
			min="1"
			max={Math.max(1, order.length)}
			step="1"
			value={ordinal(order, shownPage - 1)}
			disabled={phase !== 'ready'}
			dir={rtl ? 'rtl' : 'ltr'}
			onchange={(e) => openPage(order[Number(e.currentTarget.value) - 1] ?? 0)}
		/>
		{@render stepButton(rtl ? 'prev' : 'next')}
		<span class="pct" aria-hidden="true">{percentText}</span>
		{#if left}<span class="time-left" data-testid="time-left">{left}</span>{/if}
	</footer>

	<span class="visually-hidden" role="status" aria-live="polite">{where}</span>
</div>

{#if asking}
	<Modal title={t('common.hidePageQuestion')} onclose={() => (asking = null)} ownKeys>
		<p>{t('common.hidePageIn', { count: asking.change.comics })}</p>
		{#if asking.change.page_only}
			<p class="muted">{t('common.hidePageOnly')}</p>
		{:else if !asking.change.exact}
			<p class="muted">{t('common.hidePageMore')}</p>
		{/if}
		<div class="actions">
			<button
				class="btn"
				data-autofocus
				disabled={hideBusy}
				onclick={() => asking && void setHidden(asking.index, true)}
			>
				{t('common.hideButton')}
			</button>
			<button class="btn secondary" onclick={() => (asking = null)}>{t('common.cancel')}</button>
		</div>
	</Modal>
{/if}

{#if noting !== null}
	<NoteDialog
		title={t('web.clippings.savePage')}
		busy={saving}
		error={cropError}
		onsave={(note) => noting && void savePage(noting.page, WHOLE_PAGE, note)}
		onclose={() => (noting = null)}
	>
		<p>{t('common.pageN', { page: noting.page + 1 })}</p>
	</NoteDialog>
{/if}

{#if cropping}
	<CropDialog
		src={pageUrl(itemId, pages[cropping.page].index, 1400)}
		label={t('common.pageN', { page: cropping.page + 1 })}
		busy={saving}
		error={cropError}
		onsave={(rect, note) => cropping && void savePage(cropping.page, rect, note)}
		onclose={() => (cropping = null)}
	/>
{/if}

{#snippet endCard()}
	<div class="end" bind:this={endEl} role="region" aria-label={t('web.comic.endOf', { title })}>
		<p>{t('web.comic.reachedEnd', { title })}</p>
		<div class="actions">
			{#if next}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
				<a class="btn" href={next.href}>{t('web.comic.next', { label: next.label })}</a>
			{/if}
			{#if seriesHref}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
				<a class="btn secondary" href={seriesHref}>{t('web.comic.backToSeries')}</a>
			{/if}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
			<a class="btn secondary" href={backHref}>{t('web.reader.backToBook')}</a>
		</div>
	</div>
{/snippet}

<style>
	.reader {
		--reader-bg: var(--comic-bg);
		--reader-fg: var(--comic-fg);
		--reader-link: var(--comic-link);
		position: fixed;
		inset: 0 0 var(--miniplayer-h, 0px) 0;
		z-index: 20;
		display: flex;
		flex-direction: column;
		background: var(--reader-bg);
		color: var(--reader-fg);
	}

	.bar {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.4rem clamp(0.6rem, 3vw, 1.25rem);
		background: color-mix(in srgb, var(--reader-bg) 92%, var(--reader-fg));
		flex: 0 0 auto;
	}

	.bar.top {
		padding-top: calc(0.4rem + env(safe-area-inset-top, 0px));
		border-bottom: 1px solid color-mix(in srgb, var(--reader-fg) 15%, transparent);
	}

	.bar.bottom {
		padding-bottom: calc(0.4rem + env(safe-area-inset-bottom, 0px));
		border-top: 1px solid color-mix(in srgb, var(--reader-fg) 15%, transparent);
	}

	.bar[hidden] {
		display: none;
	}

	.back {
		color: var(--reader-link);
		text-decoration: none;
		font-size: 1.4rem;
		line-height: 1;
		padding: 0.2rem 0.5rem;
	}

	.title {
		flex: 1;
		margin: 0;
		font-size: 1rem;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.mark {
		display: inline-grid;
		place-items: center;
		padding: 0.35rem 0.55rem;
	}

	.mark svg {
		width: 1.1rem;
		height: 1.1rem;
		stroke: currentColor;
		stroke-width: 1.6;
		stroke-linejoin: round;
	}

	.marks {
		display: grid;
		gap: 0.75rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.marks li {
		display: grid;
		gap: 0.4rem;
	}

	.markrow {
		display: flex;
		gap: 0.5rem;
		justify-content: space-between;
	}

	.note input {
		width: 100%;
	}

	.stage {
		position: relative;
		flex: 1 1 auto;
		min-height: 0;
	}

	/* The page area scrolls (zoomed pages, tall pages); `margin: auto` on the spread centres it
	   when it is smaller. Two fingers are ours (pinch), one finger scrolls. */
	.pager {
		position: absolute;
		inset: 0;
		display: flex;
		overflow: auto;
		overscroll-behavior: contain;
		touch-action: pan-x pan-y;
		outline: none;
		user-select: none;
		-webkit-user-select: none;
	}

	.visit-slot {
		position: absolute;
		top: 0.5rem;
		left: 0;
		right: 0;
		z-index: 3;
		pointer-events: none;
	}

	.hidden-mark {
		position: absolute;
		bottom: 0.5rem;
		left: 0.5rem;
		z-index: 3;
		pointer-events: none;
		padding: 0.15rem 0.5rem;
		border-radius: 4px;
		background: var(--reader-bg);
		border: 1px solid var(--reader-link);
		font-size: 0.8rem;
	}

	.outline {
		position: absolute;
		pointer-events: none;
		border: 3px solid var(--comic-link);
		border-radius: 3px;
	}

	.spread {
		position: relative;
		margin: auto;
		flex: none;
		display: flex;
		align-items: flex-start;
	}

	.spread.double {
		justify-content: center;
	}

	.spread.fade {
		animation: fade-in 0.12s ease-out;
	}

	@keyframes fade-in {
		from {
			opacity: 0.4;
		}
		to {
			opacity: 1;
		}
	}

	.spread img {
		display: block;
		flex: none;
	}

	.fit-width {
		width: calc(100% * var(--zoom));
	}

	.fit-width img {
		width: calc(100% / var(--across));
		height: auto;
	}

	.fit-height {
		width: calc(100% * var(--zoom));
		height: calc(100% * var(--zoom));
		justify-content: center;
		align-items: stretch;
	}

	.fit-height img {
		flex: 0 1 auto;
		height: 100%;
		width: auto;
		max-width: calc(100% / var(--across));
		object-fit: contain;
	}

	.fit-original {
		width: max-content;
	}

	.fit-original img {
		height: auto;
		max-width: none;
	}

	/* A page with borders cut or read in halves: a window on the image. Until its shape is known, no box. */
	.view {
		display: contents;
	}

	.view.sized {
		display: block;
		position: relative;
		overflow: hidden;
		flex: none;
		align-self: center;
	}

	.spread .view.sized img {
		position: absolute;
		max-width: none;
		object-fit: fill;
	}

	.range {
		display: grid;
		gap: 0.25rem;
	}

	/* Brightness, warmth and grey: a filter on drawing, the decoded image stays. */
	.stage.toned :global(img) {
		filter: var(--tone);
	}

	.fail {
		margin: 2rem;
		text-align: center;
	}

	.overlay {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		padding: 1rem;
		background: color-mix(in srgb, var(--reader-bg) 80%, transparent);
		z-index: 1;
	}

	.end {
		display: grid;
		justify-items: center;
		gap: 0.75rem;
		padding: 2rem 1rem;
		text-align: center;
	}

	.end p {
		margin: 0;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		justify-content: center;
	}

	.center {
		position: absolute;
		inset: 0;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: 0.75rem;
		text-align: center;
		padding: 1rem;
		margin: 0;
	}

	.banner {
		position: absolute;
		left: 50%;
		bottom: 1rem;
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
		color: var(--text);
		border: 1px solid var(--border);
		box-shadow: var(--shadow-lg);
		z-index: 3;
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
		color: var(--text);
		border-left: 1px solid var(--border);
		box-shadow: var(--shadow-lg);
		z-index: 2;
	}

	.settings {
		display: grid;
		gap: 1rem;
		align-content: start;
	}

	.group {
		display: grid;
		gap: 0.35rem;
	}

	.label {
		font-size: 0.85rem;
		color: var(--muted);
	}

	.small {
		font-size: 0.85rem;
		margin: 0;
	}

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}

	.seg {
		display: flex;
		border: 1px solid var(--border);
		border-radius: 8px;
		overflow: hidden;
	}

	.seg button {
		flex: 1;
		padding: 0.45rem 0.5rem;
		border: 0;
		background: transparent;
		color: var(--text);
		cursor: pointer;
	}

	.seg button + button {
		border-left: 1px solid var(--border);
	}

	.seg button[aria-pressed='true'] {
		background: var(--accent);
		color: var(--accent-text);
	}

	.seg button:disabled {
		opacity: 0.4;
		cursor: default;
	}

	.bottom input[type='range'] {
		flex: 1;
		min-width: 0;
		accent-color: var(--reader-link);
	}

	.step {
		padding: 0.2rem 0.7rem;
		font-size: 1.2rem;
		line-height: 1.2;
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
		min-width: 4.5rem;
		text-align: right;
		font-variant-numeric: tabular-nums;
		font-size: 0.85rem;
	}

	@media (max-width: 30rem) {
		.pct {
			min-width: 3.5rem;
		}

		/* Six buttons, and the last one opens the settings: all of them on a phone. */
		.bar.top {
			gap: 0.3rem;
			padding-inline: 0.4rem;
		}

		.bar.top .btn {
			padding-inline: 0.45rem;
			font-size: 0.85rem;
		}

		/* The one that grows with its number gives way first. */
		.bar.top .btn[aria-controls] {
			min-width: 0;
			overflow: hidden;
			text-overflow: ellipsis;
			white-space: nowrap;
		}

		.bar.top .btn:last-child {
			flex-shrink: 0;
		}

		.bar.top .title {
			min-width: 0;
		}
	}
</style>
