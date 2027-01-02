// The reading timer of one open reader: `ReadingTracker` wired to the browser (the screen going
// away, a tick for the minute) and to `POST /items/{id}/reading`.
import { addReading, addReadingKeepalive, type ReadingRequest } from '../api/progress';
import { Outbox } from '../outbox';
import { visiting } from '../reader/visit.svelte';
import { addSample, browserStorage, type ReadingKind } from './pace';
import { ReadingTracker, type Page, type ReadingChunk } from './tracker';

const TICK_MS = 15_000;

const outbox = new Outbox<ReadingRequest>(addReading, addReadingKeepalive);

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
		if (chunk) outbox.push(itemId, chunk);
		else void outbox.drain();
	}

	const onVisibility = () => {
		if (document.visibilityState === 'hidden') send(tracker.hide(Date.now()));
		else tracker.unhide(Date.now());
	};
	const onPageHide = () => {
		const chunk = tracker.hide(Date.now());
		outbox.leave();
		if (chunk) addReadingKeepalive(itemId, chunk);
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
