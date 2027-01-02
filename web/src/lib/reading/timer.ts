// The reading timer of one open reader: `ReadingTracker` wired to the browser (the screen going
// away, a tick for the minute) and to `POST /items/{id}/reading`.
import { addReading, addReadingKeepalive, type ReadingRequest } from '../api/progress';
import { visiting } from '../reader/visit.svelte';
import { addSample, browserStorage, type ReadingKind } from './pace';
import { ReadingTracker, type Page, type ReadingChunk } from './tracker';

const TICK_MS = 15_000;

/** Chunks not yet accepted; they outlive the reader that cut them, not the page. */
let outbox: { itemId: number; body: ReadingRequest }[] = [];
let draining = false;

async function drain(): Promise<void> {
	if (draining) return;
	draining = true;
	try {
		while (outbox.length > 0) {
			const next = outbox[0];
			try {
				await addReading(next.itemId, next.body);
			} catch (e) {
				// A refused chunk (4xx other than a timeout) can never succeed: drop it.
				const status = (e as { status?: number } | null)?.status ?? 0;
				if (status < 400 || status >= 500 || status === 408 || status === 429) break;
			}
			outbox.shift();
		}
	} finally {
		draining = false;
		// Do not grow without bound while the server is away for days.
		if (outbox.length > 200) outbox = outbox.slice(-200);
	}
}

export interface ReadingTimer {
	/** See `ReadingTracker.shown`. While a clipping is visited nothing is timed. */
	page(page: Page, turned: boolean): void;
	/** Read aloud began or stopped speaking. */
	speaking(on: boolean): void;
	/**
	 * The book's audiobook is playing with the reader following: that time is counted as listening
	 * by the player, so none of it counts as reading.
	 */
	listening(on: boolean): void;
	dispose(): void;
}

export function createReadingTimer(
	itemId: number,
	kind: ReadingKind,
	onPace: () => void = () => {}
): ReadingTimer {
	const tracker = new ReadingTracker({
		// `crypto.randomUUID` needs a secure context, and a home server is often plain http.
		newClientId: () => `w-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`,
		onSample: (seconds) => {
			addSample(browserStorage(), kind, seconds);
			onPace();
		}
	});
	let disposed = false;
	let listening = false;

	function send(chunk: ReadingChunk | null): void {
		if (chunk) outbox.push({ itemId, body: chunk });
		if (outbox.length > 0) void drain();
	}

	const onVisibility = () => {
		if (document.visibilityState === 'hidden') send(tracker.hide(Date.now()));
		else tracker.unhide(Date.now());
	};
	const onPageHide = () => {
		const chunk = tracker.hide(Date.now());
		if (chunk) outbox.push({ itemId, body: chunk });
		for (const next of outbox.splice(0)) addReadingKeepalive(next.itemId, next.body);
	};
	const onPageShow = () => tracker.unhide(Date.now());
	// Rendered without a browser (on the server, in tests) nothing is on screen to time.
	const browser = typeof document !== 'undefined';
	let timer: ReturnType<typeof setInterval> | undefined;
	if (browser) {
		document.addEventListener('visibilitychange', onVisibility);
		window.addEventListener('pagehide', onPageHide);
		window.addEventListener('pageshow', onPageShow);
		timer = setInterval(() => send(tracker.tick(Date.now())), TICK_MS);
	}

	return {
		page(page, turned) {
			if (disposed || listening) return;
			if (visiting(itemId)) send(tracker.leave(Date.now()));
			else send(tracker.shown(Date.now(), page, turned));
		},
		speaking(on) {
			if (!disposed) send(tracker.speaking(Date.now(), on && !visiting(itemId)));
		},
		listening(on) {
			if (disposed || listening === on) return;
			listening = on;
			if (on) send(tracker.leave(Date.now()));
		},
		dispose() {
			if (disposed) return;
			disposed = true;
			clearInterval(timer);
			if (browser) {
				document.removeEventListener('visibilitychange', onVisibility);
				window.removeEventListener('pagehide', onPageHide);
				window.removeEventListener('pageshow', onPageShow);
			}
			send(tracker.speaking(Date.now(), false));
			send(tracker.leave(Date.now()));
		}
	};
}
