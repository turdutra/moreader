// The player and a clipping's moment: playing it, pausing, closing or ending it must not move the
// saved position; "Continue from here" and "Back to where I was" decide what happens next.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type * as ProgressApi from '../api/progress';
import type * as WorksApi from '../api/works';

const api = vi.hoisted(() => ({
	put: vi.fn(async () => ({ kind: 'stored' })),
	keepalive: vi.fn(),
	saved: { position_s: 100, percent: 10 } as { position_s: number; percent: number } | null,
	/** The place cannot be asked for. */
	away: false
}));

vi.mock('../api/progress', async (original) => ({
	...(await original<typeof ProgressApi>()),
	getItem: async () => ({
		id: 1,
		work_id: 2,
		work_title: 'Raven',
		authors: [],
		duration_s: 1000,
		cover_url: null
	}),
	getProgress: async () => {
		if (api.away) throw new Error('away');
		return api.saved;
	},
	listChapters: async () => [],
	addListening: async () => {},
	addListeningKeepalive: () => {},
	putProgress: api.put,
	putProgressKeepalive: api.keepalive
}));
vi.mock('../api/works', async (original) => ({
	...(await original<typeof WorksApi>()),
	listItemFiles: async () => [{ id: 5, path: 'raven.mp3', duration_s: 1000, missing: false }]
}));

/** An `<audio>` element: its events come when the test says, or with play, pause and seek. */
class FakeAudio {
	static last: FakeAudio;
	listeners = new Map<string, (() => void)[]>();
	currentTime = 0;
	duration = 1000;
	readyState = 1;
	paused = true;
	preload = '';
	preservesPitch = true;
	playbackRate = 1;
	defaultPlaybackRate = 1;
	volume = 1;
	ended = false;
	src = '';
	error: object | null = null;
	constructor() {
		FakeAudio.last = this;
	}
	addEventListener(name: string, f: () => void) {
		this.listeners.set(name, [...(this.listeners.get(name) ?? []), f]);
	}
	emit(name: string) {
		for (const f of this.listeners.get(name) ?? []) f();
	}
	getAttribute() {
		return this.src;
	}
	removeAttribute() {
		this.src = '';
	}
	/** As a browser does: a new source starts at the default speed. */
	load() {
		this.playbackRate = this.defaultPlaybackRate;
		this.error = null;
	}
	/** As a browser does: an element that failed never plays again by itself. */
	fail() {
		this.error = {};
		this.emit('error');
	}
	async play() {
		if (this.error) throw new DOMException('no source', 'NotSupportedError');
		this.paused = false;
		this.emit('play');
		this.emit('playing');
	}
	pause() {
		if (this.paused) return;
		this.paused = true;
		this.emit('pause');
	}
	/** Playback reached `seconds`. */
	at(seconds: number) {
		this.currentTime = seconds;
		this.emit('timeupdate');
	}
}

const events = new Map<string, () => void>();
const target = {
	addEventListener: (name: string, f: () => void) => events.set(name, f),
	removeEventListener: () => {}
};
vi.stubGlobal('Audio', FakeAudio);
vi.stubGlobal('window', target);
vi.stubGlobal('document', { ...target, visibilityState: 'visible' });
/** The media keys, and the browser's storage. */
const keys = new Map<string, (() => void) | null>();
vi.stubGlobal('navigator', {
	mediaSession: {
		setActionHandler: (name: string, f: (() => void) | null) => keys.set(name, f),
		setPositionState: () => {}
	}
});
vi.stubGlobal('MediaMetadata', class {});
const stored = new Map<string, string>();
vi.stubGlobal('localStorage', {
	getItem: (k: string) => stored.get(k) ?? null,
	setItem: (k: string, v: string) => stored.set(k, v),
	removeItem: (k: string) => stored.delete(k)
});

const {
	closePlayer,
	continueFromHere,
	openAudio,
	player,
	pause,
	play,
	seek,
	togglePlay,
	userPlay,
	setChapterKeys,
	setRate,
	setRewindAfterPause,
	setSleep,
	skipBy,
	undoJump
} = await import('./player.svelte');
const { goBack, visiting } = await import('../reader/visit.svelte');

const settle = () => new Promise((r) => setTimeout(r, 0));
/** The positions sent to the server. */
const sent = () =>
	[...api.put.mock.calls, ...api.keepalive.mock.calls].map(
		(c) => (c as unknown as [number, { position_s: number }])[1].position_s
	);

/** The element has its metadata: the position asked for is applied. */
async function loaded() {
	FakeAudio.last.emit('loadedmetadata');
	await settle();
}

beforeEach(async () => {
	await closePlayer();
	stored.clear();
	setRewindAfterPause(true);
	setChapterKeys(false);
	api.put.mockClear();
	api.keepalive.mockClear();
});

describe('a moment opened on its own', () => {
	async function visit() {
		await openAudio(1, { autoplay: true, moment: { at: 500, span: 30 } });
		await loaded();
	}

	it('plays from there and stops at the end of the span, saving nothing', async () => {
		await visit();
		expect(player.position).toBe(500);
		expect(visiting(1)).toBe(true);
		FakeAudio.last.at(515);
		FakeAudio.last.at(531);
		expect(FakeAudio.last.paused).toBe(true);
		events.get('pagehide')!();
		await closePlayer();
		await settle();
		expect(sent()).toEqual([]);
		expect(visiting(1)).toBe(false);
	});

	it('saves nothing when paused, ended or closed in the middle', async () => {
		await visit();
		FakeAudio.last.at(510);
		pause();
		await play();
		FakeAudio.last.emit('ended');
		await closePlayer();
		await settle();
		expect(sent()).toEqual([]);
	});

	it('takes Play after the end of the moment as "Continue from here"', async () => {
		await visit();
		FakeAudio.last.at(531);
		await togglePlay();
		await settle();
		expect(visiting(1)).toBe(false);
		expect(FakeAudio.last.paused).toBe(false);
		expect(sent()).toEqual([531]);
	});

	it('takes Play after moving by hand as "Continue from here"', async () => {
		await visit();
		pause();
		seek(640);
		expect(visiting(1)).toBe(true);
		await userPlay();
		await settle();
		expect(visiting(1)).toBe(false);
		expect(sent()).toEqual([640]);
	});

	it('keeps visiting when the moment is only paused and played on', async () => {
		await visit();
		FakeAudio.last.at(510);
		pause();
		await togglePlay();
		expect(visiting(1)).toBe(true);
		FakeAudio.last.at(531);
		expect(FakeAudio.last.paused).toBe(true);
		await settle();
		expect(sent()).toEqual([]);
	});

	it('goes back to the saved position when the book is opened without a time', async () => {
		await visit();
		FakeAudio.last.at(531);
		await openAudio(1, { autoplay: true });
		await settle();
		expect(visiting(1)).toBe(false);
		expect(player.position).toBe(100);
		expect(FakeAudio.last.paused).toBe(false);
		expect(sent()).toEqual([]);
	});

	it('saves from "Continue from here" on', async () => {
		await visit();
		FakeAudio.last.at(510);
		continueFromHere();
		await settle();
		expect(visiting(1)).toBe(false);
		expect(sent()).toEqual([510]);
		FakeAudio.last.at(540);
		pause();
		await settle();
		expect(sent().at(-1)).toBe(540);
	});

	it('goes back to the saved position without writing it', async () => {
		await visit();
		FakeAudio.last.at(510);
		goBack(1);
		await settle();
		expect(player.position).toBe(100);
		expect(FakeAudio.last.paused).toBe(true);
		expect(visiting(1)).toBe(false);
		expect(sent()).toEqual([]);
	});
});

describe('a moment opened while listening', () => {
	it('saves the real position first, then nothing, and resumes where I was', async () => {
		await openAudio(1, { autoplay: true });
		await loaded();
		FakeAudio.last.at(120);
		await openAudio(1, { autoplay: true, moment: { at: 700, span: 15 } });
		await settle();
		expect(sent()).toEqual([120]);
		FakeAudio.last.at(705);
		FakeAudio.last.at(716);
		expect(FakeAudio.last.paused).toBe(true);
		await settle();
		expect(sent()).toEqual([120]);
		goBack(1);
		await settle();
		expect(player.position).toBe(120);
		expect(FakeAudio.last.paused).toBe(false);
	});

	it('does not stamp an old place as new when the player was paused', async () => {
		await openAudio(1);
		await loaded();
		await openAudio(1, { autoplay: true, moment: { at: 700, span: 15 } });
		await settle();
		expect(sent()).toEqual([]);
	});
});

// The player's small rules at work (ADR 0039, slice 1). The clock is moved by hand.
describe('the audio player', () => {
	let now = 1_000_000;
	beforeEach(() => {
		now = 1_000_000;
		vi.spyOn(Date, 'now').mockImplementation(() => now);
	});
	afterEach(() => {
		vi.restoreAllMocks();
	});

	/** Playing at `seconds`, from the saved place 100. */
	async function playing(seconds = 300) {
		await openAudio(1, { autoplay: true });
		await loaded();
		FakeAudio.last.at(seconds);
	}

	describe('after a pause', () => {
		it('goes back by its length, and saves nothing before that place is heard again', async () => {
			await playing();
			pause();
			await settle();
			api.put.mockClear();
			now += 10 * 60_000;
			await play();
			expect(player.position).toBe(280);
			expect(FakeAudio.last.currentTime).toBe(280);
			FakeAudio.last.at(290);
			pause();
			await settle();
			expect(sent()).toEqual([]);
			await play();
			FakeAudio.last.at(305);
			pause();
			await settle();
			expect(sent()).toEqual([305]);
		});

		it('also when the browser resumes by itself', async () => {
			await playing();
			pause();
			now += 10 * 60_000;
			await FakeAudio.last.play();
			expect(FakeAudio.last.currentTime).toBe(280);
		});

		it('does not when switched off, nor after the listener moved', async () => {
			await playing();
			pause();
			now += 10 * 60_000;
			setRewindAfterPause(false);
			await play();
			expect(player.position).toBe(300);
			setRewindAfterPause(true);
			pause();
			now += 10 * 60_000;
			skipBy(30);
			await play();
			expect(player.position).toBe(330);
		});

		it('also when the book is opened again', async () => {
			await playing(100);
			pause();
			await closePlayer();
			now += 60_000;
			await openAudio(1, { autoplay: true });
			await loaded();
			expect(FakeAudio.last.currentTime).toBe(90);
		});
	});

	describe('undo of a jump', () => {
		it('offers the place of the first of several jumps, and goes there', async () => {
			await playing();
			skipBy(30);
			expect(player.undo).toBeNull();
			seek(600);
			now += 5_000;
			seek(800);
			expect(player.undo).toBe(330);
			expect(player.marks.map((m) => m.position_s)).toEqual([600, 330]);
			undoJump();
			expect(player.position).toBe(330);
			expect(player.undo).toBeNull();
		});

		it('goes after a minute of listening', async () => {
			await playing();
			seek(600);
			for (let i = 0; i <= 11; i += 1) {
				FakeAudio.last.at(600 + i * 5);
				now += 5_000;
			}
			expect(player.undo).toBe(300);
			FakeAudio.last.at(660);
			expect(player.undo).toBeNull();
		});

		it('is not offered during a visit of a moment', async () => {
			await playing();
			await openAudio(1, { moment: { at: 700, span: 15 } });
			seek(200);
			expect(player.undo).toBeNull();
		});
	});

	it('skips with "next" and "previous" of the media keys, or changes chapter when asked', async () => {
		await playing();
		keys.get('nexttrack')!();
		expect(player.position).toBe(330);
		keys.get('previoustrack')!();
		expect(player.position).toBe(315);
		setChapterKeys(true);
		keys.get('previoustrack')!();
		expect(player.position).toBe(0);
	});

	it('keeps the speed of the book, also when the file is loaded again', async () => {
		await playing();
		setRate(1.5);
		await closePlayer();
		await openAudio(1);
		await loaded();
		expect(player.rate).toBe(1.5);
		expect(FakeAudio.last.playbackRate).toBe(1.5);
		FakeAudio.last.load();
		expect(FakeAudio.last.playbackRate).toBe(1.5);
	});

	describe('the sleep timer', () => {
		/** A one-minute timer, run to its end. */
		async function slept() {
			await playing();
			setSleep({ kind: 'minutes', minutes: 1 });
			now += 52_500;
			FakeAudio.last.at(352);
			expect(FakeAudio.last.volume).toBe(0.5);
			now += 7_500;
			FakeAudio.last.at(360);
		}

		it('fades, then goes back by the fade and stops', async () => {
			await slept();
			expect(FakeAudio.last.paused).toBe(true);
			expect(FakeAudio.last.volume).toBe(1);
			expect(player.position).toBe(345);
			expect(player.sleep).toBeNull();
			await settle();
			expect(sent().at(-1)).toBe(345);
		});

		it('starts again with "play" just after, and not later', async () => {
			await slept();
			now += 30_000;
			await play();
			expect(player.sleep).toEqual({ kind: 'minutes', endsAtMs: now + 60_000 });
			setSleep(null);
			await slept();
			now += 30_001;
			await play();
			expect(player.sleep).toBeNull();
		});

		it('starts again with "play" during the fade', async () => {
			await playing();
			setSleep({ kind: 'minutes', minutes: 1 });
			now += 50_000;
			FakeAudio.last.at(350);
			await userPlay();
			expect(player.sleep).toEqual({ kind: 'minutes', endsAtMs: now + 60_000 });
			expect(FakeAudio.last.volume).toBe(1);
			setSleep(null);
		});
	});
});

describe('a place of before', () => {
	beforeEach(() => (api.away = false));

	it('is not stamped as new by a player that is only paused, when the page or the player closes', async () => {
		await openAudio(1, { autoplay: true });
		await loaded();
		FakeAudio.last.at(130);
		pause();
		await settle();
		expect(sent()).toEqual([130]);
		// Hours later, when another device is much further.
		events.get('pagehide')!();
		await closePlayer();
		await settle();
		expect(sent()).toEqual([130]);
	});

	it('is not written at all by a book that was opened and closed', async () => {
		await openAudio(1);
		await loaded();
		events.get('pagehide')!();
		await closePlayer();
		await settle();
		expect(sent()).toEqual([]);
	});

	it('that cannot be had is no start from the beginning: nothing opens, and Play asks again', async () => {
		api.away = true;
		await openAudio(1, { autoplay: true });
		expect(player.status).toBe('error');
		expect(player.error).not.toBeNull();
		await closePlayer();
		expect(sent()).toEqual([]);
		api.away = false;
		await openAudio(1, { autoplay: true });
		expect(player.status).toBe('ready');
		expect(player.position).toBe(100);
	});
});

describe('a file that cannot be played', () => {
	it('says so, keeps the place, and is loaded anew by Play', async () => {
		await openAudio(1, { autoplay: true });
		await loaded();
		FakeAudio.last.at(140);
		FakeAudio.last.fail();
		await settle();
		expect(player.playing).toBe(false);
		expect(player.error).not.toBeNull();
		expect(sent()).toEqual([140]);
		FakeAudio.last.currentTime = 0;
		await togglePlay();
		await loaded();
		expect(player.error).toBeNull();
		expect(player.playing).toBe(true);
		expect(FakeAudio.last.currentTime).toBe(140);
	});
});
