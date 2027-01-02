// Wires a `SaveQueue` to the progress API and to the browser: saves a little after the position
// stops changing, when the tab is hidden, when the page closes (a `keepalive` request survives it)
// and again when the connection comes back after a failure.
import {
	putProgress,
	putProgressKeepalive,
	type ProgressInfo,
	type PutProgressRequest
} from '../api/progress';
import { SaveQueue } from './saveQueue';
import { visiting } from './visit.svelte';

export interface ProgressSaver {
	/** Remember the latest position; it is sent soon. Ignored while the item is being visited. */
	save(body: PutProgressRequest): void;
	/** Send what is waiting now. */
	flush(): Promise<void>;
	/** Stop: send what is waiting, remove the listeners. */
	dispose(): void;
}

export interface ProgressSaverOptions {
	delayMs?: number;
	maxWaitMs?: number;
	/** The server had a newer position (another device read further): this is its row. */
	onStale?: (current: ProgressInfo) => void;
}

export function createProgressSaver(
	itemId: number,
	options: ProgressSaverOptions = {}
): ProgressSaver {
	let latestStale: ProgressInfo | null = null;
	const queue = new SaveQueue<PutProgressRequest>({
		delayMs: options.delayMs ?? 1500,
		maxWaitMs: options.maxWaitMs ?? 10_000,
		async save(body) {
			const result = await putProgress(itemId, body);
			if (result.kind === 'stale') {
				latestStale = result.current;
				return 'stale';
			}
			return 'saved';
		},
		onStale: () => {
			if (latestStale) options.onStale?.(latestStale);
		}
	});

	let leaving = false;
	const onPageHide = () => {
		leaving = true;
		const unsent = queue.unsent;
		if (unsent) putProgressKeepalive(itemId, unsent);
	};
	// Back from the browser's cache: what could not be sent then is still in the queue.
	const onPageShow = () => (leaving = false);
	const onVisibility = () => {
		// Closing, the page is hidden too: that was sent above.
		if (document.visibilityState === 'hidden' && !leaving) void queue.flush();
	};
	const onOnline = () => queue.retryNow();
	let disposed = false;
	window.addEventListener('pagehide', onPageHide);
	window.addEventListener('pageshow', onPageShow);
	window.addEventListener('online', onOnline);
	document.addEventListener('visibilitychange', onVisibility);

	return {
		save: (body) => {
			if (!disposed && !visiting(itemId)) queue.schedule(body);
		},
		flush: () => queue.flush(),
		dispose() {
			disposed = true;
			window.removeEventListener('pagehide', onPageHide);
			window.removeEventListener('pageshow', onPageShow);
			window.removeEventListener('online', onOnline);
			document.removeEventListener('visibilitychange', onVisibility);
			void queue.flush().finally(() => queue.dispose());
		}
	};
}

/** Unix seconds now: the `updated_at` of a position. */
export function nowSeconds(): number {
	return Math.floor(Date.now() / 1000);
}
