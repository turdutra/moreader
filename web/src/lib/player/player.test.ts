// The player and a clipping's moment: playing it, pausing, closing or ending it must not move the
// saved position; "Continue from here" and "Back to where I was" decide what happens next.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type * as ProgressApi from '../api/progress';
import type * as WorksApi from '../api/works';

const api = vi.hoisted(() => ({
	put: vi.fn(async () => ({ kind: 'stored' })),
	keepalive: vi.fn(),
	saved: { position_s: 100, percent: 10 } as { position_s: number; percent: number } | null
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
	getProgress: async () => api.saved,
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
	src = '';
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
	load() {}
	async play() {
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
vi.stubGlobal('navigator', {});

const {
	closePlayer,
	continueFromHere,
	openAudio,
	player,
	pause,
	play,
	seek,
	togglePlay,
	userPlay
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
