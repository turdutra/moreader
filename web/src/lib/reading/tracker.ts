// Timing what is read (ADR 0039, slice 3): from page shown to page left, cut into chunks for
// `POST /items/{id}/reading`. Pure: every call says what time it is. The app's
// `data/reading/ReadingTracker.kt` has the same rules, and both are held to the table in
// `tracker.table.json`.

/** A page open for less than this does not count. */
export const MIN_PAGE_MS = 3000;
/** A page open for longer counts as this long. */
export const MAX_PAGE_MS = 120_000;
/** Chunks go out at most this often, and on leaving. */
export const SEND_EVERY_MS = 60_000;
/** The most words a chunk carries (the server refuses more). */
export const MAX_WORDS = 100_000;

export interface Page {
	/** Which page it is: the same id again is the same page. */
	id: string;
	/** Words on it, null when the text is not known. */
	words: number | null;
	/** Book pages on screen (2 in a spread); 1 when left out. */
	pages?: number;
	/**
	 * Scroll mode: the part of the book on screen, as `[from, to]`. It stays the same page until
	 * less than half of what was first there is still on screen.
	 */
	window?: [number, number];
}

export interface ReadingChunk {
	/** Unix seconds. */
	started_at: number;
	seconds: number;
	words: number | null;
	client_id: string;
}

export interface TrackerOptions {
	newClientId: () => string;
	/** The seconds one book page took, from pages that were turned: for the time left. */
	onSample?: (seconds: number) => void;
}

interface Open {
	page: Page;
	/** Time counted up to `since`. */
	ms: number;
	/** Of `ms` (capped), what is in `pending` already. */
	committed: number;
	/** The clock runs from here, null while it stands. */
	since: number | null;
	/** Where the uncommitted time began. */
	from: number | null;
	/** Read aloud was on while it was shown: its time says nothing about the reader's pace. */
	spoken: boolean;
}

function samePage(open: Page, next: Page): boolean {
	if (open.id === next.id) return true;
	if (!open.window || !next.window) return false;
	const [a, b] = open.window;
	const overlap = Math.min(b, next.window[1]) - Math.max(a, next.window[0]);
	return b > a && overlap >= (b - a) / 2;
}

export class ReadingTracker {
	#opts: TrackerOptions;
	#open: Open | null = null;
	#hidden = false;
	/** While read aloud speaks: counted up to here. */
	#spokeAt: number | null = null;
	/** Counted and not sent, in ms. */
	#pending = 0;
	#words: number | null = null;
	#startedAt: number | null = null;
	#sentAt: number | null = null;

	constructor(options: TrackerOptions) {
		this.#opts = options;
	}

	/**
	 * A page is on screen. `turned`: the one before was left by turning the page (or by read aloud
	 * going on), not by a jump: only then do its words and its time per page count.
	 */
	shown(now: number, page: Page, turned: boolean): ReadingChunk | null {
		this.#sentAt ??= now;
		if (this.#open && samePage(this.#open.page, page)) return this.tick(now);
		this.#close(now, turned);
		const running = !this.#hidden && this.#spokeAt === null;
		this.#open = {
			page,
			ms: 0,
			committed: 0,
			since: running ? now : null,
			from: null,
			spoken: this.#spokeAt !== null
		};
		return this.tick(now);
	}

	/** The page is left with none after it: the reader closed, or a visit began. */
	leave(now: number): ReadingChunk | null {
		this.#speech(now);
		this.#close(now, false);
		return this.#cut(now);
	}

	/** The screen went away. Read aloud goes on counting. */
	hide(now: number): ReadingChunk | null {
		this.#hidden = true;
		this.#speech(now);
		if (this.#spokeAt === null) this.#stop(now);
		return this.#cut(now);
	}

	/** The screen is back. */
	unhide(now: number): void {
		this.#hidden = false;
		const open = this.#open;
		if (open && this.#spokeAt === null) open.since ??= now;
	}

	/** Read aloud began or stopped speaking. */
	speaking(now: number, on: boolean): ReadingChunk | null {
		this.#sentAt ??= now;
		if (on) {
			if (this.#spokeAt === null) {
				this.#stop(now);
				if (this.#open) this.#open.spoken = true;
				this.#spokeAt = now;
			}
			return this.tick(now);
		}
		if (this.#spokeAt === null) return null;
		this.#speech(now);
		this.#spokeAt = null;
		if (this.#open && !this.#hidden) this.#open.since = now;
		return this.#cut(now);
	}

	/** Call now and then: sends what is owed once a minute. */
	tick(now: number): ReadingChunk | null {
		this.#speech(now);
		if (this.#sentAt !== null && now - this.#sentAt >= SEND_EVERY_MS) return this.#cut(now);
		return null;
	}

	/** Count what read aloud has spoken so far. A suspended device speaks nothing. */
	#speech(now: number): void {
		if (this.#spokeAt === null) return;
		const ms = Math.min(Math.max(0, now - this.#spokeAt), MAX_PAGE_MS);
		if (ms > 0) {
			this.#startedAt ??= this.#spokeAt;
			this.#pending += ms;
		}
		this.#spokeAt = now;
	}

	/** Stop the page's clock and count the page if it has been open long enough. */
	#stop(now: number): void {
		const open = this.#open;
		if (!open || open.since === null) return;
		open.from ??= open.since;
		open.ms += Math.max(0, now - open.since);
		open.since = null;
		const total = Math.min(open.ms, MAX_PAGE_MS);
		if (total < MIN_PAGE_MS) return;
		if (total > open.committed) {
			this.#startedAt ??= open.from;
			this.#pending += total - open.committed;
			open.committed = total;
		}
		open.from = null;
	}

	#close(now: number, turned: boolean): void {
		this.#speech(now);
		this.#stop(now);
		const open = this.#open;
		this.#open = null;
		if (!open || !turned) return;
		const total = Math.min(open.ms, MAX_PAGE_MS);
		if (total < MIN_PAGE_MS && !open.spoken) return;
		if (open.page.words !== null) this.#words = (this.#words ?? 0) + open.page.words;
		if (!open.spoken) this.#opts.onSample?.(total / 1000 / Math.max(1, open.page.pages ?? 1));
	}

	#cut(now: number): ReadingChunk | null {
		const seconds = Math.min(3600, Math.floor(this.#pending / 1000));
		if (seconds < 1) return null;
		const chunk: ReadingChunk = {
			started_at: Math.floor((this.#startedAt ?? now) / 1000),
			seconds,
			words: this.#words === null ? null : Math.min(MAX_WORDS, this.#words),
			client_id: this.#opts.newClientId()
		};
		this.#pending -= seconds * 1000;
		this.#words = null;
		this.#startedAt = this.#pending > 0 ? now : null;
		this.#sentAt = now;
		return chunk;
	}
}
