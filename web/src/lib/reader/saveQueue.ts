// Saving a position without hammering the server, and without losing it.
//
// A reader reports its position many times a second; the server only needs the latest one every
// now and then. `SaveQueue` keeps the latest value and sends it
//  - once the position has been quiet for `delayMs` (debounce), but
//  - at the latest `maxWaitMs` after the first unsaved change (so a long read is still saved), and
//  - at once on `flush()` (page hidden, reader closed).
// A failed send (offline, 5xx) is retried with growing waits and `retryNow()` (the browser came
// back online); a newer value replaces the one waiting. Only one send is in flight at a time.
// A `stale` answer (the server has a newer position from another device) drops the value: the next
// real change will carry a newer time and win.

export type SaveOutcome = 'saved' | 'stale';

export interface SaveQueueOptions<T> {
	/** Send one value. Resolve `saved` or `stale`; reject for a failure that is worth retrying. */
	save: (value: T) => Promise<SaveOutcome>;
	/** Quiet time before a change is sent. */
	delayMs: number;
	/** The longest a change may wait, however busy the reader is. */
	maxWaitMs: number;
	/** Waits between retries of a failed send; the last one repeats. */
	retryDelaysMs?: number[];
	onStale?: (value: T) => void;
	onError?: (error: unknown) => void;
}

const DEFAULT_RETRY_DELAYS_MS = [5_000, 15_000, 60_000];

export class SaveQueue<T> {
	#opts: SaveQueueOptions<T>;
	#pending: { value: T } | null = null;
	#sending: { value: T } | null = null;
	#firstChangeAt = 0;
	#timer: ReturnType<typeof setTimeout> | undefined;
	#inFlight: Promise<void> | null = null;
	#failures = 0;
	#disposed = false;

	constructor(options: SaveQueueOptions<T>) {
		this.#opts = options;
	}

	/** The value waiting to be sent, if any (also while a send is retrying). */
	get pending(): T | undefined {
		return this.#pending?.value;
	}

	/** Remember the latest value; it is sent after the quiet time (or `maxWaitMs`). */
	schedule(value: T): void {
		if (this.#disposed) return;
		const now = Date.now();
		if (this.#pending === null) this.#firstChangeAt = now;
		this.#pending = { value };
		if (this.#failures > 0) return; // a retry is already waiting; it will send the latest
		const wait = Math.max(
			0,
			Math.min(this.#opts.delayMs, this.#firstChangeAt + this.#opts.maxWaitMs - now)
		);
		this.#arm(wait);
	}

	/** Send the waiting value now (and wait for it). Does nothing when nothing is waiting. */
	async flush(): Promise<void> {
		this.#clearTimer();
		await this.#run();
	}

	/**
	 * For `pagehide`: the value that may not have arrived, waiting or on its way (the browser ends a
	 * request of a page that closes). The caller sends it with a `keepalive` request; twice does no
	 * harm. It stays here: a page that comes back from the browser's cache goes on.
	 */
	get unsent(): T | undefined {
		return (this.#pending ?? this.#sending)?.value;
	}

	/** The connection is back: skip the retry wait. */
	retryNow(): void {
		if (this.#failures > 0 && this.#pending !== null) {
			this.#clearTimer();
			void this.#run();
		}
	}

	dispose(): void {
		this.#disposed = true;
		this.#clearTimer();
	}

	#arm(ms: number): void {
		this.#clearTimer();
		this.#timer = setTimeout(() => {
			this.#timer = undefined;
			void this.#run();
		}, ms);
	}

	#clearTimer(): void {
		if (this.#timer !== undefined) clearTimeout(this.#timer);
		this.#timer = undefined;
	}

	async #run(): Promise<void> {
		if (this.#inFlight) {
			await this.#inFlight; // the send in flight may leave a newer value behind
			if (this.#pending === null) return;
		}
		if (this.#pending === null) return;
		const sending = this.#pending;
		this.#pending = null;
		this.#sending = sending;
		const job = this.#send(sending.value);
		this.#inFlight = job;
		try {
			await job;
		} finally {
			this.#inFlight = null;
			this.#sending = null;
		}
	}

	async #send(value: T): Promise<void> {
		try {
			const outcome = await this.#opts.save(value);
			this.#failures = 0;
			if (outcome === 'stale') this.#opts.onStale?.(value);
		} catch (error) {
			this.#opts.onError?.(error);
			// Keep the value for a retry unless a newer one has already replaced it.
			this.#pending ??= { value };
			const delays = this.#opts.retryDelaysMs ?? DEFAULT_RETRY_DELAYS_MS;
			const wait = delays[Math.min(this.#failures, delays.length - 1)] ?? 60_000;
			this.#failures += 1;
			if (!this.#disposed) this.#arm(wait);
			return;
		}
		// A newer value arrived while this one was being sent.
		if (this.#pending !== null && !this.#disposed) {
			this.#firstChangeAt = Date.now();
			this.#arm(this.#opts.delayMs);
		}
	}
}
