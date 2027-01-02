// Time read and listened on its way to the server. Chunks wait here while it is away: they outlive
// the reader that cut them, but not the page. They belong to whoever was signed in when they were
// cut, and are never sent for somebody else.
import { session } from './session.svelte';

/** Do not grow without bound while the server is away for days. */
const MAX_WAITING = 200;

interface Waiting<T> {
	user: number | null;
	itemId: number;
	body: T;
}

export class Outbox<T> {
	#waiting: Waiting<T>[] = [];
	#draining = false;

	constructor(
		private readonly send: (itemId: number, body: T) => Promise<unknown>,
		/** For a page that closes: nobody waits for the answer. */
		private readonly sendLeaving: (itemId: number, body: T) => void,
		private readonly user: () => number | null = () => session.user?.id ?? null
	) {}

	push(itemId: number, body: T): void {
		this.#waiting.push({ user: this.user(), itemId, body });
		void this.drain();
	}

	/** Send what waits, in order, until something cannot be sent. */
	async drain(): Promise<void> {
		if (this.#draining) return;
		this.#draining = true;
		try {
			for (let next = this.#mine()[0]; next; next = this.#mine()[0]) {
				try {
					await this.send(next.itemId, next.body);
				} catch (e) {
					// A refused chunk can never succeed: it is dropped. Not for a server that is away or
					// busy, nor for a session that ended: the same person may sign in again.
					const status = (e as { status?: number } | null)?.status ?? 0;
					if (status < 400 || status >= 500 || [401, 408, 429].includes(status)) break;
				}
				const sent = next;
				this.#waiting = this.#waiting.filter((w) => w !== sent);
			}
		} finally {
			this.#draining = false;
			this.#waiting = this.#waiting.slice(-MAX_WAITING);
		}
	}

	/** The page closes: send all of it without waiting. */
	leave(): void {
		const mine = this.#mine();
		this.#waiting = [];
		for (const { itemId, body } of mine) this.sendLeaving(itemId, body);
	}

	/** What the person who is signed in may send. What is another one's goes. */
	#mine(): Waiting<T>[] {
		const user = this.user();
		if (user !== null) this.#waiting = this.#waiting.filter((w) => w.user === user);
		return this.#waiting.filter((w) => w.user === user);
	}
}
