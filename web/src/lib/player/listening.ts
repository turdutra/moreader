// Counting listening time and cutting it into chunks for `POST /items/{id}/listening`.
// Time is counted on the wall clock while the audio is playing (an hour at 2x speed is half an
// hour listened). The player calls `tick` on every time update and `flush` when it pauses or the
// page is hidden. A chunk gets a `client_id` so a retried upload is not counted twice.

export interface ListeningChunk {
	seconds: number;
	/** Unix seconds. */
	started_at: number;
	client_id: string;
}

export interface TrackerOptions {
	/** A chunk is cut when this many seconds have been counted. */
	chunkSeconds?: number;
	/** The most one tick may add (a frozen tab or a sleeping laptop must not count as listening). */
	maxTickSeconds?: number;
	newClientId: () => string;
}

export class ListeningTracker {
	#opts: Required<TrackerOptions>;
	#counted = 0; // seconds counted and not yet in a chunk (fractions included)
	#startedAtMs = 0;
	#lastMs: number | null = null;

	constructor(options: TrackerOptions) {
		this.#opts = { chunkSeconds: 60, maxTickSeconds: 5, ...options };
	}

	/** Playback is running at `nowMs`. Returns the chunk that became full, if any. */
	tick(nowMs: number): ListeningChunk | null {
		if (this.#lastMs !== null) {
			const delta = (nowMs - this.#lastMs) / 1000;
			if (delta > 0) {
				if (this.#counted === 0) this.#startedAtMs = this.#lastMs;
				this.#counted += Math.min(delta, this.#opts.maxTickSeconds);
			}
		}
		this.#lastMs = nowMs;
		if (this.#counted >= this.#opts.chunkSeconds) return this.#cut(this.#opts.chunkSeconds);
		return null;
	}

	/** Playback stopped (paused, ended, page hidden). Closes the running stretch and returns what is owed. */
	flush(nowMs: number): ListeningChunk | null {
		this.tick(nowMs);
		this.#lastMs = null;
		return this.#counted >= 1 ? this.#cut(this.#counted) : null;
	}

	/** Forget the running stretch without counting it (a seek or a new book resets the clock). */
	reset(): void {
		this.#lastMs = null;
	}

	#cut(seconds: number): ListeningChunk {
		const whole = Math.max(1, Math.min(3600, Math.floor(seconds)));
		const chunk: ListeningChunk = {
			seconds: whole,
			started_at: Math.floor(this.#startedAtMs / 1000),
			client_id: this.#opts.newClientId()
		};
		this.#counted = Math.max(0, this.#counted - whole);
		this.#startedAtMs = this.#lastMs ?? this.#startedAtMs;
		return chunk;
	}
}
