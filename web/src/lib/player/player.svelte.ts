// The audio player: one `<audio>` element for the whole app, so playback survives navigation (the
// mini player in the root layout shows `player`). A multi-file audiobook is ONE timeline
// (timeline.ts); the element just swaps files. Lock-screen controls come from the Media Session API.
//
// Position, sleep timer and listening time are plain logic in timeline.ts / sleepTimer.ts /
// listening.ts (tested). This file glues them to the element, the API and the browser.
import { t } from '../i18n/index.svelte';
import {
	addListening,
	addListeningKeepalive,
	getItem,
	getProgress,
	type ProgressInfo,
	listChapters,
	type ListeningRequest
} from '../api/progress';
import { Outbox } from '../outbox';
import { beforeSignOut } from '../session.svelte';
import { fileContentUrl, listItemFiles } from '../api/works';
import { basename, errorMessage, sortTracks } from '../format';
import { createProgressSaver, nowSeconds, type ProgressSaver } from '../reader/progressSaver';
import { audioLocator, audioPercent } from '../reader/locator';
import {
	endVisit,
	goBack,
	keepPlace,
	leaveItem,
	looking,
	startLook,
	startVisit,
	visiting
} from '../reader/visit.svelte';
import { loadMap, otherProgress } from '../inStep/load';
import { decline, declined, listeningOffer, type Offer } from '../inStep/offer';
import { ListeningTracker, type ListeningChunk } from './listening';
import {
	AFTER_MS,
	FADE_MS,
	OFFER_MS,
	SERIES_MS,
	backFrom,
	chapterStartAt,
	isJump,
	restartEnd,
	rewindTarget
} from './playbackRules';
import {
	addMark,
	chooseSpeed,
	loadChapterKeys,
	loadMarks,
	loadRewindAfterPause,
	speedFor,
	storeChapterKeys,
	storeRewindAfterPause,
	type PlayMark
} from './playerStore';
import { sleepDue, sleepVolume, startSleep, type SleepSpec, type SleepTimer } from './sleepTimer';
import {
	buildTimeline,
	chapterIndexAt,
	clampPosition,
	currentSectionEnd,
	locate,
	resumePosition,
	skip,
	toChapters,
	toPosition,
	tracksAsChapters,
	withDuration,
	type Chapter,
	type Timeline
} from './timeline';

export const REWIND_S = 15;
export const FORWARD_S = 30;
export const SPEEDS = [0.75, 1, 1.25, 1.5, 1.75, 2, 2.25, 2.5] as const;

export type PlayerStatus = 'idle' | 'loading' | 'ready' | 'error';

interface TrackInfo {
	fileId: number;
	title: string;
}

/** What the UI shows. Everything is updated by the functions below; do not write to it elsewhere. */
export const player = $state({
	status: 'idle' as PlayerStatus,
	error: null as string | null,
	itemId: null as number | null,
	workId: null as number | null,
	title: '',
	authors: '',
	coverUrl: null as string | null,
	playing: false,
	buffering: false,
	/** Seconds from the start of the whole audiobook. */
	position: 0,
	/** Length of the whole audiobook in seconds (0 until known). */
	total: 0,
	rate: 1,
	/** The chapter list: the book's own, or one entry per file when it has none. */
	chapters: [] as Chapter[],
	chapterIndex: -1,
	trackCount: 0,
	sleep: null as SleepTimer | null,
	/** Ticks every second while a sleep timer runs, so its label counts down. */
	clock: Date.now(),
	/** Where "Back to ..." leads after a jump, or null. */
	undo: null as number | null,
	/** "Where I was": the book's newest jumps and pauses. */
	marks: [] as PlayMark[],
	/** Go back a little after a pause. */
	rewindAfterPause: true,
	/** "Next" and "previous" of a headset or keyboard change chapter instead of skipping. */
	chapterKeys: false,
	/** Where reading got to, offered until it is answered or the listener moves (ADR 0040). */
	inStep: null as Offer | null
});

// ---- module state (not reactive) ----
let audio: HTMLAudioElement | null = null;
let timeline: Timeline = buildTimeline([]);
let tracks: TrackInfo[] = [];
let realChapters: Chapter[] = [];
let trackIndex = 0;
let pendingOffset: number | null = null;
let autoplayAfterLoad = false;
let saver: ProgressSaver | null = null;
let tracker: ListeningTracker | null = null;
const outbox = new Outbox<ListeningRequest>(addListening, addListeningKeepalive);
let openToken = 0;
/** The place the server was last told, or told us: saving it again would stamp an old place as new. */
let keptAt = 0;
/** Where the moment being played ends: playback stops there. */
let momentEnd: number | null = null;
/** The pause on the way back from a visit: nothing moved, so it saves nothing. */
let quietPause = false;
/**
 * During a visit: the moment is over (it played to its end, or the listener moved by hand), so the
 * next press of Play means "Continue from here".
 */
let playContinues = false;
let sleepInterval: ReturnType<typeof setInterval> | undefined;
let lastPositionStateAt = 0;
const deviceKey = randomKey();

// ---- pauses and jumps ----

/** The pause that has not been resumed yet. */
let pauseMark: PlayMark | null = null;
/** Playing was heard since the last pause was noted. */
let wasPlaying = false;
/**
 * Set after going back by itself: nothing is saved until playing passes this place again, so that
 * other devices never take the step back for the listener's wish.
 */
let heldUntil: number | null = null;
let undoAt = 0;
/** Listening since the undo was offered, and the last time it was counted. */
let undoHeard = 0;
let undoTick: number | null = null;
let sleepSpec: SleepSpec | null = null;
/**
 * The sleep timer that "play" starts again: from the start of its fade until a while after it fired.
 * `until` is null while the timer runs and playing goes on.
 */
let again: { spec: SleepSpec; until: number | null } | null = null;

function randomKey(): string {
	try {
		return crypto.randomUUID();
	} catch {
		return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
	}
}

function el(): HTMLAudioElement {
	if (audio) return audio;
	audio = new Audio();
	audio.preload = 'metadata';
	audio.preservesPitch = true;
	player.rewindAfterPause = loadRewindAfterPause();
	player.chapterKeys = loadChapterKeys();
	wire(audio);
	if (typeof window !== 'undefined') {
		window.addEventListener('pagehide', onPageHide);
		window.addEventListener('online', () => void outbox.drain());
	}
	beforeSignOut(closePlayer);
	return audio;
}

// ---- opening an audiobook ----

/** A clipping's moment: `span` seconds from `at`. */
export interface Moment {
	at: number;
	span: number;
}

/**
 * Load an audiobook into the player (resuming where the server says) and, with `autoplay`, start it.
 * Opening the one that is already loaded just plays it, from the saved position if a moment of it
 * was being visited. With `moment` it is visited instead: that stretch plays and stops, and the
 * saved position does not move (visit.svelte.ts). With `from` ("Listen from where you stopped
 * reading") it starts there instead of where listening stopped.
 */
export async function openAudio(
	itemId: number,
	options: { autoplay?: boolean; moment?: Moment; look?: boolean; from?: number } = {}
): Promise<void> {
	el();
	const moment = options.moment;
	if (player.itemId === itemId && player.status === 'ready') {
		if (options.look && !visiting(itemId)) {
			// What was heard until now is kept; from here on nothing is.
			flushListening();
			saveNow();
			startLook(itemId);
		} else if (moment) visitMoment(itemId, moment);
		else if (visiting(itemId)) goBack(itemId);
		if (options.from !== undefined) seek(options.from);
		else if (!moment && !player.playing) void offerAgain(itemId);
		if (options.autoplay) await play();
		return;
	}
	const token = (openToken += 1);
	await closeCurrent();
	// Another one was opened, or the player closed, while the last place was being saved.
	if (token !== openToken) return;
	player.status = 'loading';
	player.error = null;
	player.itemId = itemId;
	try {
		const [item, files, chapterRows, saved] = await Promise.all([
			getItem(itemId),
			listItemFiles(itemId),
			listChapters(itemId).catch(() => []),
			// Without the place nothing opens: playing from the start would be saved over it.
			getProgress(itemId)
		]);
		if (token !== openToken) return;
		const playable = sortTracks(files.filter((f) => !f.missing));
		if (playable.length === 0) throw new Error(t('web.player.noFile'));

		tracks = playable.map((f) => ({
			fileId: f.id,
			title: basename(f.path).replace(/\.[^.]+$/, '')
		}));
		timeline = buildTimeline(playable.map((f) => ({ id: f.id, duration_s: f.duration_s ?? null })));
		if (timeline.total === 0 && item.duration_s) {
			// No per-file lengths: trust the item's total for a one-file book.
			timeline = buildTimeline([{ id: playable[0].id, duration_s: item.duration_s }]);
		}
		realChapters = toChapters(chapterRows, timeline.total);

		player.workId = item.work_id;
		player.title = item.work_title;
		player.authors = item.authors
			.filter((c) => c.role === 'author')
			.map((c) => c.name)
			.join(', ');
		player.coverUrl = item.cover_url ?? null;
		player.trackCount = playable.length;

		const resume = resumePosition(
			timeline,
			saved ? { position_s: saved.position_s, percent: saved.percent } : null
		);
		// A clipping's moment wins over where listening stopped, without replacing it.
		const asked = moment?.at ?? options.from;
		keptAt = resume;
		const start =
			asked !== undefined ? Math.min(Math.max(0, asked), timeline.total || asked) : resume;
		if (moment) {
			startVisit(itemId, () => returnTo(resume, false));
			momentEnd = start + moment.span;
			playContinues = false;
		}
		if (options.look) startLook(itemId);
		player.position = start;
		player.marks = loadMarks(itemId);
		// The pause that ended the last time: play goes back a little from it.
		pauseMark = !moment && player.marks[0]?.kind === 'pause' ? player.marks[0] : null;
		setSpeed(speedFor(itemId, SPEEDS));
		refreshTimelineState();
		saver = createProgressSaver(itemId, { delayMs: 15_000, maxWaitMs: 15_000 });
		tracker = new ListeningTracker({
			newClientId: () => `${deviceKey}-${(clientSeq += 1)}`
		});
		const where = locate(timeline, start);
		loadTrack(where.index, where.offset, false);
		player.status = 'ready';
		setupMediaSession();
		updateMediaPosition(true);
		if (!moment && options.from === undefined) void offerReading(itemId, start, saved, token);
		if (options.autoplay) await play();
	} catch (e) {
		if (token !== openToken) return;
		player.status = 'error';
		player.error = errorMessage(e);
	}
}

let clientSeq = 0;

/** "You read on, to about here", when the ebook was used after this audiobook was. */
async function offerReading(
	itemId: number,
	here: number,
	saved: ProgressInfo | null,
	token: number
): Promise<void> {
	if (player.workId === null) return;
	const map = await loadMap(player.workId, itemId);
	if (token !== openToken || !map || map.audio_item_id !== itemId) return;
	const ebook = await otherProgress(map, itemId);
	if (token !== openToken || ebook === undefined || visiting(itemId)) return;
	const offer = listeningOffer(map, here, ebook, saved);
	player.inStep = offer && !declined(itemId, offer) ? offer : null;
}

/** The loaded, paused book is opened again: reading may have gone on since. */
async function offerAgain(itemId: number): Promise<void> {
	const token = openToken;
	const saved = await getProgress(itemId).catch(() => undefined);
	if (saved !== undefined) await offerReading(itemId, player.position, saved, token);
}

export function goInStep(): void {
	const offer = player.inStep;
	if (offer) seek(offer.seconds);
}

export function stayInStep(): void {
	const offer = player.inStep;
	if (offer && player.itemId !== null) decline(player.itemId, offer);
	player.inStep = null;
}

/** Play a moment of the book that is loaded; what was being heard is saved first. */
function visitMoment(itemId: number, moment: Moment): void {
	if (!visiting(itemId)) {
		// Only what really moved: a paused player must not stamp an old place as new.
		if (player.playing) saveNow();
		else void saver?.flush();
		const from = player.position;
		const resume = player.playing;
		startVisit(itemId, () => returnTo(from, resume));
	}
	// A visit has its own way back.
	player.undo = null;
	jumpTo(moment.at);
	momentEnd = clampPosition(timeline, moment.at) + moment.span;
	playContinues = false;
}

/** "Back to where I was": called while still visiting, so nothing is saved on the way. */
function returnTo(position: number, resume: boolean): void {
	if (!resume && player.playing) {
		quietPause = true;
		pause();
	}
	jumpTo(position);
	if (resume) void play();
}

/** "Keep this place": what was "Just look" is listening now. */
export function keepListening(): void {
	// What was heard while looking is not counted.
	flushListening();
	keepPlace(player.itemId);
	saveHere();
}

/** Listen on from here: the visit is over and the position counts again. */
export function continueFromHere(): void {
	endVisit(player.itemId);
	momentEnd = null;
	saveHere();
	void play();
}

function refreshTimelineState(): void {
	player.total = timeline.total;
	player.chapters =
		realChapters.length > 0
			? realChapters
			: tracksAsChapters(
					timeline,
					tracks.map((t) => t.title)
				);
	player.chapterIndex = chapterIndexAt(player.chapters, player.position);
}

/** Point the element at track `index`; `offset` seconds in is applied when its metadata arrives. */
function loadTrack(index: number, offset: number, autoplay: boolean): void {
	const a = el();
	player.error = null;
	trackIndex = index;
	pendingOffset = offset;
	autoplayAfterLoad = autoplay;
	a.src = fileContentUrl(tracks[index].fileId);
	a.load();
}

async function closeCurrent(): Promise<void> {
	// Save the position first: stopping the element resets its clock.
	if (player.status === 'ready') {
		// Closed while playing: that is a pause too.
		notePause();
		audio?.pause();
		flushListening();
		await finishSaving();
	}
	const a = audio;
	if (a) {
		a.removeAttribute('src');
		a.load();
	}
	saver = null;
	tracker = null;
	momentEnd = null;
	// After the last save: nothing of a visit was stored.
	leaveItem(player.itemId);
	clearSleep();
	player.playing = false;
	player.buffering = false;
	player.position = 0;
	player.total = 0;
	player.chapters = [];
	player.chapterIndex = -1;
	player.trackCount = 0;
	player.undo = null;
	player.marks = [];
	player.inStep = null;
	pauseMark = null;
	wasPlaying = false;
	heldUntil = null;
	again = null;
	pendingOffset = null;
}

/** Stop and hide the player (sign-out, or the user closed it). */
export async function closePlayer(): Promise<void> {
	openToken += 1;
	await closeCurrent();
	player.status = 'idle';
	player.error = null;
	player.itemId = null;
	player.workId = null;
	player.title = '';
	player.authors = '';
	player.coverUrl = null;
	clearMediaSession();
}

async function finishSaving(): Promise<void> {
	if (!saver) return;
	saveNow();
	const s = saver;
	await s.flush();
	s.dispose();
}

// ---- controls ----

export async function play(): Promise<void> {
	const a = audio;
	if (!a || player.status !== 'ready') return;
	if (player.total > 0 && player.position >= player.total - 0.5) jumpTo(0);
	// During the sleep timer's fade and just after it, "play" means "give me that time again".
	restartSleep();
	rewindForResume();
	if (a.error) {
		// The server was away, say: an element that failed plays again only when it is loaded anew.
		const { index, offset } = locate(timeline, player.position);
		loadTrack(index, offset, true);
		return;
	}
	try {
		await a.play();
	} catch (e) {
		// Autoplay was blocked, or the file cannot be decoded: the play button stays available.
		if ((e as { name?: string } | null)?.name !== 'AbortError') {
			player.playing = false;
		}
	}
}

export function pause(): void {
	audio?.pause();
}

/**
 * Play, as the listener asked (the buttons, the media keys). After a visited moment has ended, or
 * after moving by hand, it is "Continue from here".
 */
export async function userPlay(): Promise<void> {
	if (playContinues && visiting(player.itemId)) continueFromHere();
	else await play();
}

export async function togglePlay(): Promise<void> {
	if (player.playing) pause();
	else await userPlay();
}

/**
 * "Listen" on a book's page: from where I was, or pause and resume when it is the loaded one.
 * While a moment of it is being listened to, "Listen" means from where I was.
 */
export function listenTo(itemId: number): void {
	if (player.itemId === itemId && player.status === 'ready' && !visiting(itemId)) {
		if (!player.playing) void offerAgain(itemId);
		void togglePlay();
	} else void openAudio(itemId, { autoplay: true });
}

/**
 * The listener moves by hand to `position` seconds on the whole-book timeline. `explicit`: to a
 * chapter, a bookmark or along the bar, which can be undone however short.
 */
export function seek(position: number, explicit = true): void {
	// Moved by hand: the offer of another place is answered.
	if (explicit) player.inStep = null;
	if (!audio || player.status !== 'ready') return;
	const from = positionNow();
	const to = clampPosition(timeline, position);
	// A visit has its own way back.
	if (!visiting(player.itemId) && isJump(from, to, explicit)) {
		mark('jump', from);
		offerUndo(from);
	}
	jumpTo(to);
}

/** "Back to ...": to where the jump began. */
export function undoJump(): void {
	const to = player.undo;
	if (to === null) return;
	player.undo = null;
	jumpTo(to);
}

function offerUndo(from: number): void {
	const now = Date.now();
	const series = player.undo !== null && now - undoAt < SERIES_MS;
	undoAt = now;
	undoHeard = 0;
	if (!series) player.undo = from;
}

/** Move to a chosen place: nothing is taken back from it, and it is saved. */
function jumpTo(position: number): void {
	if (!audio || player.status !== 'ready') return;
	// The listener moved: the moment no longer ends playback. (The visit's own moves set this
	// back, or end the visit.)
	momentEnd = null;
	playContinues = true;
	pauseMark = null;
	heldUntil = null;
	place(clampPosition(timeline, position));
	saveSoon();
	updateMediaPosition(true);
}

/** Point the element at `target`, changing file when needed. */
function place(target: number): void {
	const a = el();
	const { index, offset } = locate(timeline, target);
	player.position = target;
	player.chapterIndex = chapterIndexAt(player.chapters, target);
	tracker?.reset();
	if (index === trackIndex && a.readyState > 0) {
		a.currentTime = offset;
		pendingOffset = null;
	} else if (index === trackIndex) {
		pendingOffset = offset;
	} else {
		loadTrack(index, offset, player.playing);
	}
}

/** Where the element is on the whole book (or is about to be). */
/** Where the audio is at this moment; `player.position` is where it last said it was. */
export function positionNow(): number {
	const offset = pendingOffset ?? audio?.currentTime;
	return offset === undefined || Number.isNaN(offset)
		? player.position
		: toPosition(timeline, trackIndex, offset);
}

export function skipBy(delta: number): void {
	seek(skip(timeline, positionNow(), delta), false);
}

// ---- pauses ----

/** Remember a pause or a jump in "Where I was". */
function mark(kind: PlayMark['kind'], position: number, back = 0): PlayMark {
	const made: PlayMark = { kind, position_s: position, at: Date.now(), back_s: back };
	if (player.itemId !== null) player.marks = addMark(player.itemId, made);
	return made;
}

/** Playing stopped: remember where and when. */
function notePause(): void {
	if (!wasPlaying) return;
	wasPlaying = false;
	// A paused fade: "play" can still start the timer again for a while.
	if (again && player.sleep) again.until = Date.now() + AFTER_MS + FADE_MS;
	if (player.status !== 'ready' || visiting(player.itemId)) return;
	pauseMark = mark('pause', positionNow());
}

/** Goes back a little after a pause, once; never saved as a move backwards (`heldUntil`). */
function rewindForResume(): void {
	const noted = pauseMark;
	pauseMark = null;
	if (!noted || !player.rewindAfterPause || visiting(player.itemId)) return;
	const position = clampPosition(timeline, positionNow());
	const target = rewindTarget(
		position,
		noted.position_s,
		noted.back_s,
		Date.now() - noted.at,
		chapterStartAt(player.chapters, position)
	);
	if (target === null) return;
	heldUntil = position;
	place(target);
	updateMediaPosition(true);
}

export function setRewindAfterPause(on: boolean): void {
	player.rewindAfterPause = on;
	storeRewindAfterPause(on);
}

export function setChapterKeys(on: boolean): void {
	player.chapterKeys = on;
	storeChapterKeys(on);
}

/** The file playing now (stored in a bookmark next to the time). */
export function currentFileId(): number | null {
	return tracks[trackIndex]?.fileId ?? null;
}

export function rewind(): void {
	skipBy(-REWIND_S);
}

export function forward(): void {
	skipBy(FORWARD_S);
}

export function goToChapter(index: number): void {
	const c = player.chapters[index];
	if (c) seek(c.start_s);
}

/** "Previous chapter": the start of this one, or of the one before when it just began. */
export function previousChapter(): void {
	const i = player.chapterIndex;
	if (i < 0) return seek(0);
	if (player.position - player.chapters[i].start_s > 3 || i === 0) return goToChapter(i);
	goToChapter(i - 1);
}

export function nextChapter(): void {
	const next = player.chapterIndex + 1;
	if (next < player.chapters.length) goToChapter(next);
}

export function setRate(rate: number): void {
	if (!SPEEDS.includes(rate as (typeof SPEEDS)[number])) return;
	setSpeed(rate);
	chooseSpeed(player.itemId, rate);
	updateMediaPosition(true);
}

function setSpeed(rate: number): void {
	player.rate = rate;
	if (!audio) return;
	// Loading the next file sets the speed back to the default one.
	audio.defaultPlaybackRate = rate;
	audio.playbackRate = rate;
}

// ---- sleep timer ----

export function setSleep(spec: SleepSpec | null): void {
	clearSleep();
	again = null;
	if (!spec) return;
	startTimer(spec, currentSectionEnd(timeline, player.chapters, player.position));
}

function startTimer(spec: SleepSpec, sectionEnd: number): void {
	const timer = startSleep(spec, Date.now(), sectionEnd);
	if (!timer) return;
	sleepSpec = spec;
	player.sleep = timer;
	player.clock = Date.now();
	if (timer.kind === 'minutes') {
		sleepInterval = setInterval(() => {
			player.clock = Date.now();
			checkSleep();
		}, 1000);
	}
}

/** The same timer again, from here: "play" during the fade or just after. */
function restartSleep(): void {
	const open = again;
	if (!open) return;
	again = null;
	if (open.until !== null && Date.now() > open.until) return;
	clearSleep();
	const position = clampPosition(timeline, positionNow());
	startTimer(open.spec, restartEnd(timeline, player.chapters, position, player.rate));
}

function clearSleep(): void {
	player.sleep = null;
	if (sleepInterval !== undefined) clearInterval(sleepInterval);
	sleepInterval = undefined;
	if (audio) audio.volume = 1;
}

/** Fade, and stop when the timer is due; true when it fired. */
function checkSleep(): boolean {
	const timer = player.sleep;
	if (!timer) return false;
	const position = positionNow();
	if (!sleepDue(timer, Date.now(), position)) {
		const volume = sleepVolume(timer, Date.now(), position, player.rate);
		if (volume < 1 && player.playing && sleepSpec) again = { spec: sleepSpec, until: null };
		if (audio) audio.volume = volume;
		return false;
	}
	if (player.playing) sleepFired(position, chapterStartAt(player.chapters, position));
	// Ran out while paused: nothing to stop and nothing to go back over.
	else clearSleep();
	return true;
}

/** The timer ran out: the place goes back by the length of the fade, and the book stops. */
function sleepFired(from: number, chapterStart: number): void {
	const spec = sleepSpec;
	clearSleep();
	again = spec ? { spec, until: Date.now() + AFTER_MS } : null;
	const to = backFrom(from, player.rate, chapterStart);
	// This pause is noted here, with what it already took back.
	wasPlaying = false;
	heldUntil = null;
	place(to);
	pause();
	player.playing = false;
	if (!visiting(player.itemId)) pauseMark = mark('pause', to, from - to);
	saveNow();
}

// ---- the audio element ----

function wire(a: HTMLAudioElement): void {
	a.addEventListener('loadedmetadata', () => {
		const known = a.duration;
		if (Number.isFinite(known) && known > 0) {
			const learned = withDuration(timeline, trackIndex, known);
			// Only believe a clearly different length (the scanner's value is usually exact).
			if (learned !== timeline && Math.abs(known - (timeline.durations[trackIndex] ?? 0)) > 1) {
				timeline = learned;
				refreshTimelineState();
			}
		}
		if (pendingOffset !== null) {
			a.currentTime = pendingOffset;
			pendingOffset = null;
		}
		if (autoplayAfterLoad) {
			autoplayAfterLoad = false;
			void a.play().catch(() => undefined);
		}
	});
	a.addEventListener('play', () => {
		player.playing = true;
		// Playing that did not come through `play()` (the browser resumed by itself).
		rewindForResume();
	});
	a.addEventListener('playing', () => {
		player.playing = true;
		player.buffering = false;
		wasPlaying = true;
		tracker?.reset();
		updateMediaPosition(true);
		setMediaPlaybackState();
	});
	a.addEventListener('waiting', () => {
		player.buffering = true;
		undoTick = null;
	});
	a.addEventListener('canplay', () => (player.buffering = false));
	a.addEventListener('pause', () => {
		player.playing = false;
		player.buffering = false;
		flushListening();
		undoTick = null;
		if (quietPause) {
			quietPause = false;
			wasPlaying = false;
		} else {
			// The end of a file is not a pause of the listener's.
			if (!a.ended) notePause();
			saveNow();
		}
		updateMediaPosition(true);
		setMediaPlaybackState();
	});
	a.addEventListener('seeked', () => onTime());
	a.addEventListener('timeupdate', onTime);
	a.addEventListener('ratechange', () => updateMediaPosition(true));
	a.addEventListener('ended', onEnded);
	a.addEventListener('error', () => {
		if (!a.getAttribute('src')) return;
		player.playing = false;
		player.buffering = false;
		player.error = t('web.player.cannotPlay');
		flushListening();
		saveNow();
	});
}

function onTime(): void {
	const a = audio;
	if (!a || player.status !== 'ready' || pendingOffset !== null) return;
	const position = toPosition(timeline, trackIndex, a.currentTime);
	player.position = position;
	player.chapterIndex = chapterIndexAt(player.chapters, position);
	if (player.playing) {
		const chunk = tracker?.tick(Date.now()) ?? null;
		if (chunk) queueListening(chunk);
		countUndo();
		if (checkSleep()) return;
		if (momentEnd !== null && position >= momentEnd) {
			momentEnd = null;
			playContinues = true;
			pause();
			return;
		}
		saveSoon();
	}
	updateMediaPosition(false);
}

/** The offer of "Back to ..." goes after a minute of listening. */
function countUndo(): void {
	const now = Date.now();
	if (player.undo !== null && undoTick !== null) {
		undoHeard += Math.min(Math.max(0, now - undoTick), 5000);
		if (undoHeard >= OFFER_MS) player.undo = null;
	}
	undoTick = now;
}

function onEnded(): void {
	const a = audio;
	if (!a) return;
	const endOfTrack =
		(timeline.offsets[trackIndex] ?? 0) + (timeline.durations[trackIndex] ?? a.duration);
	player.position = Math.max(player.position, endOfTrack);
	if (trackIndex + 1 < tracks.length) {
		if (sleepDue(player.sleep, Date.now(), player.position)) {
			// The chapter that ended with the file, not the one that starts at this very second.
			sleepFired(player.position, chapterStartAt(player.chapters, player.position - 0.01));
			return;
		}
		loadTrack(trackIndex + 1, 0, true);
		return;
	}
	// The end of the book.
	player.playing = false;
	wasPlaying = false;
	pauseMark = null;
	again = null;
	player.position = timeline.total;
	flushListening();
	saveHere(true);
	clearSleep();
}

// ---- saving the position ----

function currentBody(finished = false) {
	const fileId = tracks[trackIndex]?.fileId ?? 0;
	const total = player.total > 0 ? player.total : null;
	// Until a newly loaded file has jumped there, the element still says 0.
	const offset =
		pendingOffset ?? (audio && !Number.isNaN(audio.currentTime) ? audio.currentTime : 0);
	const position = finished && total !== null ? total : player.position;
	if (heldUntil !== null) {
		// Gone back by itself and not yet heard again: the stored place stays.
		if (position < heldUntil - 0.5) return null;
		heldUntil = null;
	}
	return {
		locator: audioLocator(fileId, position, offset, total),
		percent: finished ? 100 : audioPercent(position, total),
		position_s: position,
		updated_at: nowSeconds()
	};
}

/** Queue the position for a save (the saver sends it every ~15 seconds at most). */
function saveSoon(): void {
	if (!saver || player.status !== 'ready') return;
	const body = currentBody();
	// Paused for hours, say: another device may be further since.
	if (body && Math.abs(body.position_s - keptAt) >= 0.5) keep(body);
}

function saveNow(): void {
	saveSoon();
	void saver?.flush();
}

/** The listener said so, or finished the book: this place counts, moved or not. */
function saveHere(finished = false): void {
	if (!saver || player.status !== 'ready') return;
	const body = currentBody(finished);
	if (body) keep(body);
	void saver.flush();
}

function keep(body: NonNullable<ReturnType<typeof currentBody>>): void {
	if (!saver || visiting(player.itemId)) return;
	keptAt = body.position_s;
	saver.save(body);
}

// ---- listening sessions ----

function queueListening(chunk: ListeningChunk): void {
	if (player.itemId === null || looking(player.itemId)) return;
	outbox.push(player.itemId, {
		seconds: chunk.seconds,
		started_at: chunk.started_at,
		client_id: chunk.client_id
	});
}

function flushListening(): void {
	const chunk = tracker?.flush(Date.now()) ?? null;
	if (chunk) queueListening(chunk);
}

function onPageHide(): void {
	notePause();
	flushListening();
	saveSoon();
	outbox.leave();
}

// ---- Media Session (lock screen, notification, headset buttons) ----

function setupMediaSession(): void {
	if (!('mediaSession' in navigator)) return;
	const ms = navigator.mediaSession;
	const artwork: MediaImage[] = player.coverUrl
		? [
				{ src: `${player.coverUrl}?size=full`, sizes: '512x768' },
				{ src: `${player.coverUrl}?size=thumb`, sizes: '256x384' }
			]
		: [];
	ms.metadata = new MediaMetadata({
		title: player.title,
		artist: player.authors,
		album: t('common.audiobook'),
		artwork
	});
	const set = (action: MediaSessionAction, handler: MediaSessionActionHandler | null) => {
		try {
			ms.setActionHandler(action, handler);
		} catch {
			// this browser does not support the action
		}
	};
	set('play', () => void userPlay());
	set('pause', () => pause());
	set('seekbackward', (d) => skipBy(-(d.seekOffset ?? REWIND_S)));
	set('seekforward', (d) => skipBy(d.seekOffset ?? FORWARD_S));
	set('seekto', (d) => {
		if (typeof d.seekTime === 'number') seek(d.seekTime);
	});
	// A wrong press on a headset must not lose the place: skip, unless chapters were asked for.
	set('previoustrack', () => (player.chapterKeys ? previousChapter() : rewind()));
	set('nexttrack', () => (player.chapterKeys ? nextChapter() : forward()));
	set('stop', () => pause());
}

function setMediaPlaybackState(): void {
	if (!('mediaSession' in navigator)) return;
	navigator.mediaSession.playbackState = player.playing ? 'playing' : 'paused';
}

/** Tell the OS where we are on the whole book (not only in the current file). */
function updateMediaPosition(force: boolean): void {
	if (!('mediaSession' in navigator) || !(player.total > 0)) return;
	const now = Date.now();
	if (!force && now - lastPositionStateAt < 1000) return;
	lastPositionStateAt = now;
	try {
		navigator.mediaSession.setPositionState({
			duration: player.total,
			playbackRate: player.rate,
			position: Math.min(Math.max(0, player.position), player.total)
		});
	} catch {
		// some browsers reject odd values (zero duration): the OS then shows no seek bar
	}
}

function clearMediaSession(): void {
	if (!('mediaSession' in navigator)) return;
	navigator.mediaSession.metadata = null;
	navigator.mediaSession.playbackState = 'none';
	for (const action of [
		'play',
		'pause',
		'seekbackward',
		'seekforward',
		'seekto',
		'previoustrack',
		'nexttrack',
		'stop'
	] as MediaSessionAction[]) {
		try {
			navigator.mediaSession.setActionHandler(action, null);
		} catch {
			// unsupported action
		}
	}
}
