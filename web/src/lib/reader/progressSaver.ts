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

export interface ProgressSaver {
	/** Remember the latest position; it is sent soon. */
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

	const onPageHide = () => {
		const pending = queue.takePending();
		if (pending) putProgressKeepalive(itemId, pending);
	};
	const onVisibility = () => {
		if (document.visibilityState === 'hidden') void queue.flush();
	};
	const onOnline = () => queue.retryNow();
	window.addEventListener('pagehide', onPageHide);
	window.addEventListener('online', onOnline);
	document.addEventListener('visibilitychange', onVisibility);

	return {
		save: (body) => queue.schedule(body),
		flush: () => queue.flush(),
		dispose() {
			window.removeEventListener('pagehide', onPageHide);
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
