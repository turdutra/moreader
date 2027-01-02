// Which sentences to fetch from the speech server, and when to play them. Pure; the Android app has
// the same (ClipQueue.kt) and both are tested against fixtures/speech/clip-queue.json.
//
// A sentence is its own key. One is fetched at a time: the one to be said, then the next ones, one
// ahead, two once the reader had to wait for a sentence (a slow line). A failed one is asked for
// once more; failing again, it is given up when it is its turn.

export type QueueEvent =
	| ['say', string, readonly string[]]
	| ['ready', string]
	| ['failed', string]
	/** The sentence was spoken to its end. */
	| ['ended']
	/** Pause or a jump: be quiet, keep what was fetched. */
	| ['stop']
	| ['close'];

export type QueueAction =
	{ do: 'fetch' | 'abort' | 'drop' | 'play' | 'giveup'; text: string } | { do: 'halt' };

interface Clip {
	state: 'loading' | 'ready' | 'failed';
	failures: number;
}

const ATTEMPTS = 2;

export class ClipQueue {
	private readonly clips = new Map<string, Clip>();
	private current: string | null = null;
	private ahead: readonly string[] = [];
	private depth = 1;
	private playing = false;
	/** The sentence before ended by itself: a wait now is heard as a gap. */
	private finished = false;

	dispatch(event: QueueEvent): QueueAction[] {
		const out: QueueAction[] = [];
		switch (event[0]) {
			case 'say': {
				const [, text, upcoming] = event;
				this.halt(out);
				if (this.finished && this.clips.get(text)?.state !== 'ready') this.depth = 2;
				this.finished = false;
				this.current = text;
				this.ahead = upcoming.filter((t) => t !== text);
				break;
			}
			case 'ready':
			case 'failed': {
				const clip = this.clips.get(event[1]);
				if (clip?.state !== 'loading') return out;
				clip.state = event[0];
				if (event[0] === 'failed') clip.failures += 1;
				break;
			}
			case 'ended':
				if (!this.playing) return out;
				this.playing = false;
				this.finished = true;
				this.current = null;
				return out;
			case 'stop':
				this.halt(out);
				this.current = null;
				this.finished = false;
				for (const [text, clip] of this.clips) {
					if (clip.state === 'failed') this.clips.delete(text);
				}
				return out;
			case 'close':
				this.halt(out);
				this.current = null;
				this.finished = false;
				this.depth = 1;
				for (const text of [...this.clips.keys()]) this.discard(text, out);
				return out;
		}
		this.plan(out);
		return out;
	}

	private halt(out: QueueAction[]): void {
		if (this.playing) out.push({ do: 'halt' });
		this.playing = false;
	}

	private discard(text: string, out: QueueAction[]): void {
		const state = this.clips.get(text)?.state;
		if (state === 'loading') out.push({ do: 'abort', text });
		if (state === 'ready') out.push({ do: 'drop', text });
		this.clips.delete(text);
	}

	private fetch(text: string, out: QueueAction[]): void {
		const failures = this.clips.get(text)?.failures ?? 0;
		this.clips.set(text, { state: 'loading', failures });
		out.push({ do: 'fetch', text });
	}

	private plan(out: QueueAction[]): void {
		const current = this.current;
		if (current === null) return;
		const wanted = [...new Set([current, ...this.ahead.slice(0, this.depth)])];
		for (const text of [...this.clips.keys()]) {
			if (!wanted.includes(text)) this.discard(text, out);
		}
		const clip = this.clips.get(current);
		if (clip?.state === 'ready') {
			if (!this.playing) {
				this.playing = true;
				out.push({ do: 'play', text: current });
			}
		} else if (clip?.state === 'loading') {
			return;
		} else if (clip && clip.failures >= ATTEMPTS) {
			this.clips.delete(current);
			this.current = null;
			out.push({ do: 'giveup', text: current });
			return;
		} else {
			// The sentence to be said now comes before any that is on its way.
			for (const [text, other] of [...this.clips]) {
				if (other.state === 'loading') this.discard(text, out);
			}
			this.fetch(current, out);
			return;
		}
		if ([...this.clips.values()].some((c) => c.state === 'loading')) return;
		const next = wanted.find((text) => {
			const known = this.clips.get(text);
			return !known || (known.state === 'failed' && known.failures < ATTEMPTS);
		});
		if (next !== undefined) this.fetch(next, out);
	}
}
