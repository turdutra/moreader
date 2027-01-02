<script lang="ts">
	import { onDestroy, onMount, tick, untrack } from 'svelte';
	import type { ProgressInfo } from '../api/progress';
	import { annotationsExportUrl, type Annotation } from '../api/reader2';
	import type { SearchHit } from '../search/results';
	import { session } from '../session.svelte';
	import { errorMessage } from '../format';
	import type { ClippingEntry } from '../api/journal';
	import { spotOf, type Spot } from '../journal/clippings';
	import { resolvedTheme } from '../theme.svelte';
	import {
		createEpubEngine,
		type BookInfo,
		type BookLink,
		type EpubEngine,
		type FileHint,
		type Relocation,
		type TocItem
	} from '../reader/epub';
	import {
		epubLocator,
		parseLocator,
		percentOf,
		restoreTarget,
		type RestoreTarget
	} from '../reader/locator';
	import { endVisit, leaveItem, startLook, startVisit, visiting } from '../reader/visit.svelte';
	import { loadMap, otherProgress } from '../inStep/load';
	import { decline, declined, readingOffer, type ReadingOffer } from '../inStep/offer';
	import { followsVoice, getSentences } from '../api/follow';
	import type { InStep } from '../api/inStep';
	import { chapterOf, placeAt } from '../inStep/map';
	import { Follower, type FollowView } from '../follow/follower';
	import { openAudio, pause, player, positionNow, seek } from '../player/player.svelte';
	import InStepBanner from './InStepBanner.svelte';
	import { ReturnPoint } from '../reader/returnPoint.svelte';
	import { actionForKey, type PageAction } from '../reader/pageActions';
	import { createProgressSaver, nowSeconds, type ProgressSaver } from '../reader/progressSaver';
	import {
		FONT_PERCENT_MAX,
		FONT_PERCENT_MIN,
		FONT_PERCENT_STEP,
		LINE_HEIGHT_MAX,
		LINE_HEIGHT_MIN,
		LINE_HEIGHT_STEP,
		bookPart,
		BOOK_KEYS,
		loadBookSettings,
		loadSettings,
		normalizeSettings,
		saveBookSettings,
		saveSettings,
		themeColors,
		type BookSettings,
		type ReaderSettings
	} from '../reader/settings';
	import { deleteFont, listFonts, uploadFont, type Font } from '../api/fonts';
	import { fontFaces } from '../reader/fonts';
	import type { Picture } from '../reader/pictures';
	import PictureViewer from './PictureViewer.svelte';
	import TypeSettings from './TypeSettings.svelte';
	import { clippingDialogOpen } from '../journal/dialogs';
	import { browserStorage, pace, showTimeLeft, timeLeft } from '../reading/pace';
	import { screensLeft } from '../reading/screens';
	import { createReadingTimer } from '../reading/timer';
	import { ReaderTools } from '../reader/tools.svelte';
	import AnnotationsPanel from './AnnotationsPanel.svelte';
	import NotePopup from './NotePopup.svelte';
	import ReadAloudBar from './ReadAloudBar.svelte';
	import ReaderClippings from './ReaderClippings.svelte';
	import ReturnButton from './ReturnButton.svelte';
	import SearchPanel from './SearchPanel.svelte';
	import { t } from '../i18n/index.svelte';
	import SelectionPopup from './SelectionPopup.svelte';
	import VisitBanner from './VisitBanner.svelte';

	interface Props {
		itemId: number;
		/** Where the EPUB bytes come from (`/api/v1/files/{id}/content`). */
		fileUrl: string;
		title: string;
		/** Link back to the book's page. */
		backHref: string;
		initial: ProgressInfo | null;
		/** Name and MIME type for foliate-js: MOBI, AZW3 and FB2 open here too (ADR 0012). */
		fileHint?: FileHint;
		/** For the annotation export, and the book's language when the file does not say. */
		workId: number;
		workLanguage?: string | null;
		/** The book is an audiobook too: where the two go together is asked for. */
		withAudio?: boolean;
		/** Opened from a clipping: go there instead of the saved position. */
		spot?: Spot | null;
		/** "Just look" (ADR 0039): nothing is kept until "Keep this place". */
		look?: boolean;
		/** "Read from where you stopped listening" was chosen on the book's page. */
		fromListening?: boolean;
	}

	let {
		itemId,
		fileUrl,
		title,
		backHref,
		initial,
		fileHint,
		workId,
		workLanguage = null,
		withAudio = true,
		spot = null,
		look = false,
		fromListening = false
	}: Props = $props();

	// Before anything can be saved or timed.
	if (untrack(() => look && !spot)) startLook(untrack(() => itemId));

	let host: HTMLElement | undefined = $state();
	let engine = $state.raw<EpubEngine | null>(null);
	let saver: ProgressSaver | null = null;

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let failure = $state<string | null>(null);
	let book = $state<BookInfo | null>(null);
	let fraction = $state(0);
	let dragFraction = $state<number | null>(null);
	let where = $state('');
	let tocHref = $state<string | null>(null);
	let chrome = $state(true);
	let panel = $state<'none' | 'toc' | 'settings' | 'notes' | 'search'>('none');
	// 'auto' follows the app's theme (system or the user's own choice), see lib/theme.svelte.ts.
	const systemDark = $derived(resolvedTheme() === 'dark');
	const storage = browserStorage();
	// The general settings, and this book's own ("Only for this book"), which then wins for type.
	let general = $state<ReaderSettings>(loadSettings(storage));
	let own = $state<BookSettings | null>(
		loadBookSettings(
			storage,
			untrack(() => workId)
		)
	);
	const settings = $derived<ReaderSettings>({ ...general, ...own });
	let conflict = $state<ProgressInfo | null>(null);
	/** Where listening got to, offered until it is answered or a page is turned (ADR 0040). */
	let inStep = $state.raw<ReadingOffer | null>(null);
	// Positions are not saved until the saved one has been restored (opening must not overwrite it).
	let tracking = false;

	// --- annotations, search and read aloud (ADR 0020) ---
	const tools = new ReaderTools({
		itemId: untrack(() => itemId),
		info: session.info,
		language: () => engine?.language() ?? workLanguage,
		clearSelection: () => engine?.clearSelection()
	});
	/** Changes with every page, for what depends on the page on screen. */
	let pageTurns = $state(0);
	/** The search panel keeps its results while it is out of the way. */
	let searching = $state(false);
	let searchPanel: SearchPanel | undefined = $state();
	let aloud = $state(false);
	let aloudBar: ReadAloudBar | undefined = $state();
	let stageWidth = $state(0);
	let stageHeight = $state(0);
	const canSpeak = typeof speechSynthesis !== 'undefined';
	const speech = $derived(canSpeak && phase === 'ready' ? (engine?.speech() ?? null) : null);

	/** The bookmarks on the page on screen. */
	const bookmarksHere = $derived.by(() => {
		void pageTurns;
		if (phase !== 'ready') return [];
		return tools.bookmarks.filter((a) => {
			const locator = parseLocator(a.locator);
			return locator !== null && engine?.onPage(locator);
		});
	});

	$effect(() => {
		const marks = tools.marks;
		if (phase === 'ready') engine?.setMarks(marks);
	});

	function toggleBookmark() {
		if (phase !== 'ready') return;
		void tools.toggleBookmark(bookmarksHere, () => engine?.pagePosition() ?? null);
	}

	/** The page on screen, to come back to. */
	let here: Relocation | null = null;

	// --- time spent reading and time left (ADR 0039) ---
	const timer = createReadingTimer(
		untrack(() => itemId),
		'epub',
		() => (paces += 1)
	);
	const withTimeLeft = showTimeLeft(browserStorage());
	/** Grows with every page time learned. */
	let paces = $state(0);
	let pagesLeft = $state.raw<{ chapter: number | null; book: number | null } | null>(null);
	/** The last full screen's share of the book. */
	let typical: number | null = null;
	/** The page being left was turned, not jumped from. */
	let turning = false;
	let speaking = false;
	const left = $derived.by(() => {
		void paces;
		if (!withTimeLeft || !pagesLeft) return null;
		return timeLeft(pace(browserStorage(), 'epub'), pagesLeft.chapter, pagesLeft.book);
	});

	function timePage(r: Relocation, turned: boolean) {
		const s = r.screen;
		timer.page(
			{
				id: placeOf(r).toString(),
				words: r.words,
				window: r.scrolled && s ? [s.from, s.to] : undefined
			},
			turned
		);
	}

	function onSpeaking(on: boolean) {
		speaking = on;
		timer.speaking(on);
	}

	// A visit is not timed, and what is on screen when it ends counts again.
	$effect(() => {
		void visiting(itemId);
		untrack(() => here && timePage(here, false));
	});

	const START: RestoreTarget = { kind: 'fraction', fraction: 0 };

	/** The reader chose to go somewhere. */
	async function goThere(move: () => Promise<void> | undefined) {
		tools.close();
		note = null;
		tracking = true;
		follower?.letGo();
		await move();
		aloudBar?.moved();
	}

	/** Where the reader was before a jump. */
	const back = new ReturnPoint<Relocation>();
	const placeOf = (r: Relocation) => r.cfi ?? r.fraction;

	/** Go somewhere else in the book (contents, link, slider, search, highlight), with a way back. */
	async function jump(move: () => Promise<void> | undefined) {
		const from = here;
		// While visiting a clipping the way back is there already, to the saved place.
		const looking = visiting(itemId);
		await goThere(move);
		if (from && here && !looking && placeOf(here) !== placeOf(from)) back.jumped(from);
	}

	async function goBackToPlace() {
		const place = back.take();
		if (!place) return;
		await goThere(() => engine?.restore(restoreTarget(positionOf(place)) ?? START));
	}

	/** A page was turned since the book was opened. */
	let turned = false;

	/** The note of the link that was pressed, open next to it. */
	let note = $state.raw<{ text: string; hidden: boolean; link: BookLink } | null>(null);
	let pressed: BookLink | null = null;

	async function followLink(link: BookLink) {
		pressed = link;
		const found = await link.note;
		if (pressed !== link) return; // another one was pressed meanwhile
		tools.close();
		if (found) note = { ...found, link };
		else await jump(() => engine?.goToHref(link.href));
	}

	function goToNote() {
		const href = note?.link.href;
		if (href !== undefined) void jump(() => engine?.goToHref(href));
	}

	/** Says whether there was one. */
	function closeNote(): boolean {
		const was = note;
		note = null;
		was?.link.focus();
		return was !== null;
	}

	/** On a phone the side panel covers the page: get it out of the way after a jump. */
	function uncover() {
		if (window.matchMedia('(max-width: 36rem)').matches) panel = 'none';
	}

	async function jumpToAnnotation(a: Annotation) {
		const locator = parseLocator(a.locator);
		if (!locator) return;
		uncover();
		await jump(() => engine?.show(locator));
	}

	function positionOf(r: Relocation) {
		return epubLocator({
			href: r.href,
			title: r.tocLabel,
			progression: r.progression,
			totalProgression: r.fraction,
			cfi: r.cfi
		});
	}

	/** Go back to a saved position without it counting as reading. */
	async function returnTo(target: RestoreTarget) {
		follower?.letGo();
		tools.close();
		tracking = false;
		await engine?.restore(target);
		aloudBar?.moved();
		setTimeout(() => (tracking = true), 400);
	}

	async function jumpToClipping(c: ClippingEntry) {
		const locator = spotOf(c).locator;
		if (!locator) return;
		uncover();
		if (!visiting(itemId)) {
			void saver?.flush();
			const target = (here && restoreTarget(positionOf(here))) ?? START;
			startVisit(itemId, () => void returnTo(target));
		}
		await goThere(() => engine?.show(locator));
	}

	async function jumpToHit(hit: SearchHit) {
		const cfi = hit.cfi;
		if (!cfi) return;
		uncover();
		await jump(() => engine?.show({ href: '', locations: { cfi } }));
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

	function toggleAloud() {
		if (aloud) {
			aloud = false;
			return;
		}
		stopListening();
		tools.close();
		tracking = true;
		// Listening from here on is reading on: a visit ends and this place counts.
		if (visiting(itemId)) {
			endVisit(itemId);
			if (here) save(here);
		}
		// Some browsers only speak if the first call comes straight from a tap.
		speechSynthesis.speak(new SpeechSynthesisUtterance(''));
		aloud = true;
	}

	// --- following the voice (ADR 0040, level 2) ---
	/** The map, when the book has one with sentences. */
	let voiceMap = $state.raw<InStep | null>(null);
	/** Set while "Listen" is on. */
	let follower = $state.raw<Follower | null>(null);
	let attached = $state(true);
	let startingVoice = $state(false);
	let voiceNote = $state<string | null>(null);
	const canListen = $derived(voiceMap !== null && phase === 'ready' && !visiting(itemId));

	function voiceChapter(): number | null {
		const href = engine?.followHref();
		return voiceMap && href != null ? chapterOf(voiceMap, href) : null;
	}

	const followView: FollowView = {
		chapter: voiceChapter,
		showChapter: async (chapter) => {
			const href = voiceMap?.chapters[chapter];
			if (href !== undefined) await engine?.showChapter(href);
		},
		page: () => engine?.pageSpan() ?? null,
		mark: (sentence) => engine?.markSentence(sentence) ?? null,
		locate: (sentence) => engine?.locateText(sentence) ?? null,
		reveal: async (offset) => await engine?.revealText(offset)
	};

	function makeFollower(map: InStep): Follower {
		const made: Follower = new Follower({
			view: followView,
			chapters: map.chapters.length,
			chapterAt: (seconds) => {
				const place = placeAt(map, seconds);
				return place && chapterOf(map, place.href);
			},
			load: async (chapter) => {
				const found = await getSentences(workId, itemId, chapter);
				return found?.chapters.find((c) => c.chapter === chapter)?.sentences ?? [];
			},
			onChange: () => {
				if (follower !== made) return;
				attached = made.attached;
				saveVoice();
			}
		});
		return made;
	}

	/** The ebook's place is the spoken sentence, saved from the same moment as the audio's. */
	function saveVoice(): boolean {
		const spoken = follower?.attached ? follower.spoken : null;
		if (!spoken?.span || !tracking || voiceChapter() !== spoken.chapter) return false;
		const place = engine?.placeOf(spoken.span.from);
		if (!place) return false;
		// Still there, paused: an old place must not be stamped as new over another device's.
		if (placeOf(place) !== kept) save(place);
		return true;
	}

	function follow(made: Follower) {
		tools.close();
		note = null;
		inStep = null;
		aloud = false;
		uncover();
		tracking = true;
		attached = true;
		follower = made;
		const chapter = voiceChapter();
		if (chapter !== null) void made.prepare(chapter);
	}

	function stopListening() {
		if (!follower) return;
		saveVoice();
		follower.stop();
		follower = null;
		if (player.itemId === voiceMap?.audio_item_id) pause();
	}

	/** "Listen": the audiobook from the first sentence on the page. */
	async function startListening() {
		const map = voiceMap;
		if (!map || startingVoice) return;
		startingVoice = true;
		voiceNote = null;
		try {
			const made = makeFollower(map);
			const first = await made.first(voiceChapter() ?? 0, engine?.pageSpan()?.from ?? 0);
			if (!first) {
				voiceNote = t('web.reader.noVoiceHere');
				return;
			}
			await openAudio(map.audio_item_id, { autoplay: true, from: first.start });
			if (closed || visiting(itemId) || player.itemId !== map.audio_item_id) return;
			if (player.status === 'ready') follow(made);
		} catch (e) {
			voiceNote = errorMessage(e);
		} finally {
			startingVoice = false;
		}
	}

	/** Opened while this book's audiobook plays: follow at once. */
	function useVoice(map: InStep) {
		if (!followsVoice(session.info) || map.level !== 2) return;
		voiceMap = map;
		const audio = map.audio_item_id;
		if (player.itemId === audio && player.playing && !visiting(audio) && !visiting(itemId)) {
			follow(makeFollower(map));
		}
	}

	// The voice moved, or the player left this book.
	$effect(() => {
		const f = follower;
		if (!f) return;
		const seconds = player.position;
		const gone =
			player.itemId !== voiceMap?.audio_item_id || visiting(player.itemId) || visiting(itemId);
		untrack(() => {
			if (gone) {
				f.stop();
				follower = null;
			} else if (player.status === 'ready') void f.update(seconds);
		});
		// The browser says where it is four times a second only: a sentence is marked when it starts.
		const next = gone || !player.playing ? null : f.startAfter(seconds);
		if (next === null) return;
		let timer = 0;
		const arm = (from: number) => {
			timer = window.setTimeout(
				() => {
					const at = positionNow();
					if (at < next) arm(at);
					else void f.update(at);
				},
				Math.max(10, ((next - from) / player.rate) * 1000)
			);
		};
		arm(seconds);
		return () => clearTimeout(timer);
	});

	// A pause: both places are of this moment.
	$effect(() => {
		const playing = player.playing;
		untrack(() => {
			if (follower && !playing && saveVoice()) void saver?.flush();
		});
	});

	// What is heard is counted by the player; it is not reading time too.
	$effect(() => {
		const on = follower !== null && player.playing && player.itemId === voiceMap?.audio_item_id;
		untrack(() => {
			timer.listening(on);
			if (!on && here) timePage(here, false);
		});
	});

	const colors = $derived(themeColors(settings.theme, systemDark));
	const shownFraction = $derived(dragFraction ?? fraction);
	const percentText = $derived(`${Math.round(shownFraction * 100)}%`);

	function update(patch: Partial<ReaderSettings>) {
		const next = normalizeSettings({ ...settings, ...patch });
		if (!own) {
			general = next;
			return;
		}
		own = bookPart(next);
		// The theme and the layout are the same for every book.
		const shared = Object.entries(patch).filter(
			([k]) => !(BOOK_KEYS as readonly string[]).includes(k)
		);
		if (shared.length > 0) general = { ...general, ...Object.fromEntries(shared) };
	}

	function onlyThisBook(on: boolean) {
		own = on ? bookPart(settings) : null;
		saveBookSettings(storage, workId, own);
	}

	// --- own fonts (ADR 0039) ---
	const withFonts = session.info?.features?.fonts === true;
	let fonts = $state.raw<Font[] | null>(null);
	let fontError = $state<string | null>(null);
	let fontBusy = $state(false);

	// The list is for the settings only: the chosen font is loaded by its address.
	$effect(() => {
		if (!withFonts || panel !== 'settings' || untrack(() => fonts)) return;
		listFonts().then(
			(list) => (fonts = list),
			() => {}
		);
	});

	async function changeFonts(change: () => Promise<void>) {
		if (fontBusy) return;
		fontBusy = true;
		fontError = null;
		try {
			await change();
			fonts = await listFonts();
		} catch (e) {
			fontError = errorMessage(e);
		} finally {
			fontBusy = false;
		}
	}

	const addFont = (file: File) =>
		changeFonts(async () => {
			const added = await uploadFont(file);
			update({ font: `own:${added.id}` });
		});

	const removeFont = (font: Font) =>
		changeFonts(async () => {
			await deleteFont(font.id);
			if (settings.font === `own:${font.id}`) update({ font: 'book' });
		});

	const faces = (s: ReaderSettings) => fontFaces(s.font, window.location.origin);

	// --- a picture of the book, large ---
	let picture = $state.raw<(Picture & { keyboard: boolean }) | null>(null);

	function closePicture() {
		const was = picture;
		picture = null;
		if (was?.keyboard) (was.element as HTMLElement).focus?.({ preventScroll: true });
	}

	$effect(() => {
		const snapshot = $state.snapshot(settings);
		const dark = systemDark;
		saveSettings(storage, $state.snapshot(general));
		if (own)
			saveBookSettings(
				storage,
				untrack(() => workId),
				$state.snapshot(own)
			);
		// The engine reports the new layout from inside `apply`: what that handler reads and writes
		// must not become this effect's business, or it runs itself without end.
		if (phase === 'ready') untrack(() => engine?.apply(snapshot, dark, faces(snapshot)));
	});

	/** The place last saved. */
	let kept: string | number | null = null;

	/** Ignored while visiting a clipping (progressSaver.ts). */
	function save(r: Relocation) {
		if (!visiting(itemId)) kept = placeOf(r);
		saver?.save({
			locator: positionOf(r),
			percent: percentOf(r.fraction),
			updated_at: nowSeconds()
		});
	}

	function onRelocate(r: Relocation) {
		pageTurns += 1;
		fraction = r.fraction;
		tocHref = r.tocHref;
		where = r.tocLabel ?? '';
		// The same page again (foliate reports it when a link gets the focus) is no news to save.
		const same = here !== null && placeOf(here) === placeOf(r);
		here = r;
		if (r.screen?.full) typical = r.screen.to - r.screen.from;
		pagesLeft = r.screen ? screensLeft(r.screen, typical) : null;
		timePage(r, r.turned === true || turning || speaking);
		if (!tracking || same) return;
		voiceNote = null;
		// A swipe or a scroll: the user reads on from where they are.
		if (r.turned) {
			turned = true;
			inStep = null;
			endVisit(itemId);
			back.turned();
			note = null;
			follower?.letGo();
		}
		// While the pages go with the voice, the place is the sentence, not the top of the page.
		if (!saveVoice()) save(r);
		if (!r.turned) void follower?.relocated();
	}

	/** "Keep this place" after "Just look". */
	function keepHere() {
		tracking = true;
		if (here) save(here);
		void saver?.flush();
	}

	async function act(action: PageAction) {
		// With a note open the page behind it stays: a tap (or key) only closes the note.
		if (closeNote()) return;
		if (action === 'toggle-chrome') {
			// A tap with a popup open only closes it.
			if (tools.close()) return;
			chrome = !chrome;
			if (!chrome) panel = 'none';
			return;
		}
		await turn(action === 'next' ? 1 : -1);
	}

	/** A page turn of the user ends a visit, when the page really changed. */
	async function turn(direction: 1 | -1) {
		const from = here && placeOf(here);
		turned = true;
		inStep = null;
		turning = true;
		try {
			await goThere(() => (direction === 1 ? engine?.next() : engine?.prev()));
		} finally {
			turning = false;
		}
		if (!here || placeOf(here) === from) return;
		back.turned();
		if (visiting(itemId)) {
			endVisit(itemId);
			save(here);
		}
	}

	function escape() {
		if (closeNote() || tools.close()) return;
		if (panel === 'search') closeSearch();
		else panel = 'none';
	}

	function onKeydown(event: KeyboardEvent) {
		// A clipping dialog has its own keys, wherever the focus fell; so has the picture.
		if (clippingDialogOpen() || picture) return;
		const target = event.target as HTMLElement | null;
		if (event.key === 'Escape') return escape();
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
			event.preventDefault();
			return openSearch();
		}
		if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return;
		// Arrows and Space inside a panel or popup are theirs; Space presses a focused button.
		if (target?.closest('.panel, .popup')) return;
		if (event.key === ' ' && target?.closest('button, a')) return;
		if (event.ctrlKey || event.metaKey || event.altKey) return;
		const action = actionForKey(event.key, book?.rtl ?? false);
		if (action) {
			event.preventDefault();
			void act(action);
		}
	}

	async function goToToc(item: TocItem) {
		panel = 'none';
		await jump(() => engine?.goToHref(item.href));
	}

	/** `asked`: "Read from where you stopped listening" was chosen, so nobody is asked again. */
	async function offerInStep(map: InStep, asked: boolean) {
		const audio = await otherProgress(map, itemId);
		// A page turned while this was on its way: the reader is reading.
		if (audio === undefined || turned || visiting(itemId)) return;
		const now = here && here.progression !== null ? here : null;
		const offer = readingOffer(
			map,
			now && { href: now.href, progression: now.progression ?? 0 },
			initial,
			audio
		);
		if (!offer) return;
		if (asked) await goInStep(offer);
		else if (!declined(itemId, offer)) inStep = offer;
	}

	/** The book and its audiobook in step: the offer of the other place, and "Listen". */
	async function openInStep() {
		if (!withAudio) return;
		const map = await loadMap(workId, itemId);
		if (closed || !map || map.ebook_item_id !== itemId) return;
		await offerInStep(map, fromListening);
		if (!closed) useVoice(map);
	}

	async function goInStep(offer: ReadingOffer) {
		inStep = null;
		await jump(() => engine?.restore({ kind: 'href', ...offer.place }));
	}

	function stayHere(offer: ReadingOffer) {
		decline(itemId, offer);
		inStep = null;
	}

	async function jumpToConflict() {
		const current = conflict;
		conflict = null;
		// They went to another place: what was compared with the old one is moot.
		inStep = null;
		if (!current) return;
		follower?.letGo();
		tools.close();
		tracking = false;
		await engine?.restore(restoreTarget(parseLocator(current.locator)));
		// The user chose their newer position: whatever was being looked at is left.
		endVisit(itemId);
		aloudBar?.moved();
		setTimeout(() => (tracking = true), 400);
	}

	onMount(() => {
		saver = createProgressSaver(itemId, { onStale: (current) => (conflict = current) });
		const instance = createEpubEngine();
		engine = instance;
		instance.onRelocate(onRelocate);
		instance.onAction((a) => void act(a));
		instance.onCommand((c) => (c === 'escape' ? escape() : openSearch()));
		instance.onSelection((s) => {
			if (s) note = null;
			tools.select(s);
		});
		instance.onMarkClick((id, rect) => {
			if (!closeNote()) tools.openMark(id, rect);
		});
		instance.onLink((link) => void followLink(link));
		instance.onPicture((found, keyboard) => {
			// With a note or a popup open a tap only closes it.
			if (closeNote() || tools.close()) return;
			picture = { ...found, keyboard };
		});

		instance.onTextTap((offset) => {
			const chapter = voiceChapter();
			const found = chapter === null ? null : follower?.sentenceIn(chapter, offset);
			// The spoken one, and anything that is no sentence, show and hide the bars as always.
			if (!follower || !found || found === follower.spoken?.sentence) return false;
			if (closeNote() || tools.close()) return true;
			seek(found.start);
			void follower.back(player.position);
			return true;
		});

		void (async () => {
			try {
				if (!host) return;
				book = await instance.open(fileUrl, host, fileHint, workLanguage);
				const first = $state.snapshot(settings);
				instance.apply(first, systemDark, faces(first));
				phase = 'ready';
				const target = initial ? restoreTarget(parseLocator(initial.locator)) : null;
				await instance.restore(target);
				if (spot?.locator) {
					// Looking at a clipping does not move the saved position.
					const back = (initial && restoreTarget(parseLocator(initial.locator))) || START;
					startVisit(itemId, () => void returnTo(back));
					await instance.show(spot.locator);
				}
				// Late relocations from the restore itself must not count as reading.
				setTimeout(() => {
					tracking = true;
					if (!spot) void openInStep();
				}, 400);
			} catch (e) {
				if (closed) return;
				failure = errorMessage(e);
				phase = 'error';
			}
		})();
	});

	let closed = false;

	onDestroy(() => {
		closed = true;
		// The audiobook plays on.
		saveVoice();
		follower?.stop();
		follower = null;
		tools.dispose();
		saver?.dispose();
		timer.dispose();
		leaveItem(itemId);
		engine?.destroy();
	});
</script>

<svelte:window onkeydown={onKeydown} />

<div
	class="reader"
	style:--reader-bg={colors.background}
	style:--reader-fg={colors.text}
	style:--reader-link={colors.link}
	data-testid="epub-reader"
>
	<header class="bar top" hidden={!chrome}>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
		<a class="back" href={backHref} aria-label={t('web.reader.backToBook')}>←</a>
		<h1 class="title">{book?.title || title}</h1>
		{#if tools.enabled}
			<button
				class="btn icon"
				aria-pressed={bookmarksHere.length > 0}
				aria-label={bookmarksHere.length > 0
					? t('web.reader.removeBookmark')
					: t('web.reader.bookmarkPage')}
				title={t('common.bookmark')}
				disabled={phase !== 'ready'}
				onclick={toggleBookmark}
				data-testid="bookmark-toggle"
			>
				<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
					<path
						d="M6 3h12v18l-6-4-6 4z"
						fill={bookmarksHere.length > 0 ? 'currentColor' : 'none'}
					/>
				</svg>
			</button>
		{/if}
		<button
			class="btn icon"
			aria-expanded={panel === 'search'}
			aria-label={t('reader.searchInBook')}
			title={t('web.reader.searchShortcut')}
			disabled={phase !== 'ready'}
			onclick={() => (panel === 'search' ? closeSearch() : openSearch())}
		>
			<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
				<circle cx="11" cy="11" r="6.5" fill="none" />
				<path d="m16 16 4.5 4.5" />
			</svg>
		</button>
		{#if speech}
			<button
				class="btn icon"
				aria-pressed={aloud}
				aria-label={t('reader.readAloud')}
				onclick={toggleAloud}
			>
				<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
					<path d="M4 10v4h4l5 4V6l-5 4z" fill="none" />
					<path d="M16.5 9a4 4 0 0 1 0 6M19 6.5a7.5 7.5 0 0 1 0 11" fill="none" />
				</svg>
			</button>
		{/if}
		{#if canListen || follower}
			<button
				class="btn icon"
				aria-pressed={follower !== null}
				aria-label={t('common.listen')}
				title={t('common.listen')}
				disabled={startingVoice}
				onclick={() => (follower ? stopListening() : void startListening())}
				data-testid="listen-toggle"
			>
				<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
					<path d="M4 17v-5a8 8 0 0 1 16 0v5" fill="none" />
					<path d="M4 14h3v6H4zM17 14h3v6h-3z" fill="none" />
				</svg>
			</button>
		{/if}
		{#if tools.enabled}
			<button
				class="btn"
				aria-expanded={panel === 'notes'}
				onclick={() => (panel = panel === 'notes' ? 'none' : 'notes')}
			>
				{t('common.notes')}
			</button>
		{/if}
		<ReaderClippings {workId} {itemId} onjump={(c) => void jumpToClipping(c)} />
		<button
			class="btn"
			aria-expanded={panel === 'toc'}
			onclick={() => (panel = panel === 'toc' ? 'none' : 'toc')}
		>
			{t('common.contents')}
		</button>
		<button
			class="btn"
			aria-expanded={panel === 'settings'}
			onclick={() => (panel = panel === 'settings' ? 'none' : 'settings')}
		>
			Aa
		</button>
	</header>

	<div class="stage" bind:clientWidth={stageWidth} bind:clientHeight={stageHeight}>
		<div class="host" bind:this={host}></div>
		<SelectionPopup {tools} width={stageWidth} height={stageHeight} />
		{#if note}
			<NotePopup
				text={note.text}
				rect={note.link.rect}
				width={stageWidth}
				height={stageHeight}
				language={engine?.language() ?? workLanguage}
				ongo={note.hidden ? undefined : goToNote}
				onclose={closeNote}
			/>
		{/if}
		<div class="visit-slot">
			<VisitBanner {itemId} onkeep={keepHere} />
			{#if follower && !attached}
				<button
					class="btn small to-voice"
					onclick={() => void follower?.back(player.position)}
					data-testid="back-to-voice"
				>
					{t('web.reader.backToVoice')}
				</button>
			{/if}
			{#if back.place && back.fresh && !chrome && !visiting(itemId)}
				<ReturnButton place="" floating onclick={() => void goBackToPlace()} />
			{/if}
		</div>
		{#if tools.message && !tools.open}
			<p class="toast" role="status">{tools.message}</p>
		{:else if voiceNote}
			<p class="toast" role="status">{voiceNote}</p>
		{/if}
		<p class="visually-hidden" role="status">
			{follower ? t(attached ? 'web.reader.following' : 'web.reader.notFollowing') : ''}
		</p>

		{#if phase === 'loading'}
			<p class="center" role="status">{t('reader.opening')}</p>
		{:else if phase === 'error'}
			<div class="center" role="alert">
				<p>{failure}</p>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
				<a class="btn" href={backHref}>{t('web.reader.backToBook')}</a>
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
		{:else if inStep && !visiting(itemId)}
			<div class="in-step">
				<InStepBanner
					other="listened"
					title={inStep.title}
					ongo={() => inStep && void goInStep(inStep)}
					onstay={() => inStep && stayHere(inStep)}
				/>
			</div>
		{/if}

		{#if searching}
			<aside class="panel" aria-label={t('web.reader.search')} hidden={panel !== 'search'}>
				<SearchPanel
					bind:this={searchPanel}
					search={(query, signal) => engine!.search(query, signal)}
					onjump={jumpToHit}
					onclear={() => engine?.clearSearch()}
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
		{:else if panel === 'toc'}
			<aside class="panel" aria-label={t('reader.tableOfContents')}>
				{#snippet entries(items: TocItem[], depth: number)}
					<ul style:--depth={depth}>
						{#each items as item, i (i)}
							<li>
								<button class={{ current: item.href === tocHref }} onclick={() => goToToc(item)}>
									{item.label}
								</button>
								{#if item.subitems}{@render entries(item.subitems, depth + 1)}{/if}
							</li>
						{/each}
					</ul>
				{/snippet}
				{#if book && book.toc.length > 0}
					{@render entries(book.toc, 0)}
				{:else}
					<p class="muted">{t('reader.noContents')}</p>
				{/if}
			</aside>
		{:else if panel === 'settings'}
			<aside class="panel settings" aria-label={t('reader.settings')}>
				<div class="group">
					<span class="label">{t('web.reader.layout')}</span>
					<div class="seg">
						<button
							aria-pressed={settings.flow === 'paginated'}
							onclick={() => update({ flow: 'paginated' })}
						>
							{t('common.pagesMode')}
						</button>
						<button
							aria-pressed={settings.flow === 'scrolled'}
							onclick={() => update({ flow: 'scrolled' })}
						>
							{t('common.scroll')}
						</button>
					</div>
				</div>
				<div class="group">
					<span class="label">{t('web.reader.textSize', { percent: settings.fontPercent })}</span>
					<div class="seg">
						<button
							aria-label={t('reader.smallerText')}
							disabled={settings.fontPercent <= FONT_PERCENT_MIN}
							onclick={() => update({ fontPercent: settings.fontPercent - FONT_PERCENT_STEP })}
						>
							A−
						</button>
						<button
							aria-label={t('reader.largerText')}
							disabled={settings.fontPercent >= FONT_PERCENT_MAX}
							onclick={() => update({ fontPercent: settings.fontPercent + FONT_PERCENT_STEP })}
						>
							A+
						</button>
					</div>
				</div>
				<div class="group">
					<span class="label">{t('web.reader.lineSpacing', { value: settings.lineHeight })}</span>
					<div class="seg">
						<button
							aria-label={t('web.reader.tighter')}
							disabled={settings.lineHeight <= LINE_HEIGHT_MIN}
							onclick={() => update({ lineHeight: settings.lineHeight - LINE_HEIGHT_STEP })}
						>
							−
						</button>
						<button
							aria-label={t('web.reader.looser')}
							disabled={settings.lineHeight >= LINE_HEIGHT_MAX}
							onclick={() => update({ lineHeight: settings.lineHeight + LINE_HEIGHT_STEP })}
						>
							+
						</button>
					</div>
				</div>
				<div class="group">
					<span class="label">{t('common.margins')}</span>
					<div class="seg">
						{#each ['narrow', 'normal', 'wide'] as const as m (m)}
							<button aria-pressed={settings.margin === m} onclick={() => update({ margin: m })}>
								{t(`reader.margin.${m}`)}
							</button>
						{/each}
					</div>
				</div>
				<div class="group">
					<span class="label">{t('common.theme')}</span>
					<div class="seg">
						{#each ['auto', 'light', 'sepia', 'dark'] as const as name (name)}
							<button
								aria-pressed={settings.theme === name}
								onclick={() => update({ theme: name })}
							>
								{t(`reader.themeName.${name}`)}
							</button>
						{/each}
					</div>
				</div>
				<TypeSettings
					{settings}
					onlyThisBook={own !== null}
					{fonts}
					error={fontError}
					busy={fontBusy}
					onupdate={update}
					onbook={onlyThisBook}
					onupload={(file) => void addFont(file)}
					ondelete={(font) => void removeFont(font)}
				/>
				{#if book?.fixedLayout}
					<p class="muted">{t('web.reader.fixedLayout')}</p>
				{/if}
			</aside>
		{/if}
	</div>

	{#if picture}
		<PictureViewer src={picture.src} alt={picture.alt} onclose={closePicture} />
	{/if}

	{#if aloud && speech}
		<ReadAloudBar
			bind:this={aloudBar}
			source={speech}
			language={engine?.language() ?? workLanguage}
			onclose={() => (aloud = false)}
			onspeaking={onSpeaking}
		/>
	{/if}

	<footer class="bar bottom" hidden={!chrome}>
		<span class="where" title={where}>{where}</span>
		{#if back.place && !visiting(itemId)}
			<ReturnButton
				place={`${Math.round(back.place.fraction * 100)}%`}
				onclick={() => void goBackToPlace()}
			/>
		{/if}
		<input
			type="range"
			aria-label={t('reader.positionInBook')}
			min="0"
			max="1000"
			step="1"
			value={Math.round(shownFraction * 1000)}
			disabled={phase !== 'ready'}
			dir={book?.rtl ? 'rtl' : 'ltr'}
			oninput={(e) => (dragFraction = Number((e.currentTarget as HTMLInputElement).value) / 1000)}
			onchange={async (e) => {
				const value = Number((e.currentTarget as HTMLInputElement).value) / 1000;
				dragFraction = null;
				await jump(() => engine?.goToFraction(value));
			}}
		/>
		<span class="pct" aria-live="off">{percentText}</span>
		{#if left}<span class="time-left" data-testid="time-left">{left}</span>{/if}
	</footer>
</div>

<style>
	.reader {
		position: fixed;
		inset: 0 0 var(--miniplayer-h, 0px) 0;
		z-index: 20;
		display: flex;
		flex-direction: column;
		background: var(--reader-bg, var(--bg));
		color: var(--reader-fg, var(--text));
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

	.icon {
		display: inline-grid;
		place-items: center;
		padding: 0.35rem 0.5rem;
	}

	.icon svg {
		width: 1.2rem;
		height: 1.2rem;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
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
		color: var(--text);
		border: 1px solid var(--border);
		box-shadow: var(--shadow-md);
		z-index: 3;
	}

	.panel[hidden] {
		display: none;
	}

	.stage {
		position: relative;
		flex: 1 1 auto;
		min-height: 0;
	}

	.host {
		position: absolute;
		inset: 0;
	}

	.visit-slot {
		position: absolute;
		top: 0.5rem;
		left: 0;
		right: 0;
		z-index: 3;
		pointer-events: none;
	}

	.to-voice {
		display: block;
		margin: 0 auto 0.5rem;
		pointer-events: auto;
		box-shadow: var(--shadow-lg);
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

	.in-step {
		position: absolute;
		inset: auto 0 1rem;
		pointer-events: none;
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
		box-shadow: -4px 0 16px rgb(var(--shadow-color) / 0.15);
		z-index: 2;
	}

	.panel ul {
		list-style: none;
		margin: 0;
		padding: 0 0 0 calc(var(--depth, 0) * 0.9rem);
	}

	.panel li button {
		display: block;
		width: 100%;
		text-align: left;
		padding: 0.4rem 0.5rem;
		border: 0;
		border-radius: 6px;
		background: transparent;
		color: var(--text);
		cursor: pointer;
	}

	.panel li button:hover,
	.panel li button.current {
		background: var(--bg);
	}

	.panel li button.current {
		font-weight: 600;
		box-shadow: inset 3px 0 var(--accent);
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
		text-transform: capitalize;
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

	.where {
		flex: 0 1 30%;
		min-width: 0;
		font-size: 0.8rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		opacity: 0.8;
	}

	.bottom input {
		flex: 1;
		min-width: 0;
		accent-color: var(--reader-link);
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

	@media (max-width: 30rem) {
		.where {
			display: none;
		}

		.bar.top {
			flex-wrap: wrap;
			gap: 0.35rem;
		}

		/* The title takes the first line, the buttons the next. */
		.title {
			flex: 1 1 70%;
		}
	}
</style>
