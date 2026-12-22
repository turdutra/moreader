// The rows "Similar books" and "For you" (ADR 0027).
import type { SimilarBook } from './api/similar';

/** How long to wait before asking once more while the server is still fetching a list. */
export const PENDING_WAIT_MS = 6000;

/**
 * Ask for a row; when the answer is `pending`, ask once more after a while. A failure says
 * nothing: the row is a convenience. The function returned stops it, for when the page is left
 * or shows another book: nothing is shown after that.
 */
export function loadBookRow(
	ask: () => Promise<{ status: string; items: SimilarBook[] }>,
	show: (items: SimilarBook[]) => void,
	wait: number = PENDING_WAIT_MS
): () => void {
	let current = true;
	let timer: ReturnType<typeof setTimeout> | undefined;
	async function once(again: boolean) {
		try {
			const result = await ask();
			if (!current) return;
			// An empty second answer does not take away what is already shown.
			if (result.items.length > 0) show(result.items);
			if (again && result.status === 'pending') timer = setTimeout(() => void once(false), wait);
		} catch {
			// No row.
		}
	}
	void once(true);
	return () => {
		current = false;
		clearTimeout(timer);
	};
}

/** `url` if it is an https page of `site` (or of a subdomain of it), else null. */
function pageOn(site: string, url: string): string | null {
	try {
		const parsed = new URL(url);
		const host = parsed.hostname;
		const ours = host === site || host.endsWith(`.${site}`);
		return parsed.protocol === 'https:' && ours && !parsed.username && !parsed.password
			? parsed.href
			: null;
	} catch {
		return null;
	}
}

/** The address of an external book's page: only https on hardcover.app, else null. */
export const hardcoverUrl = (url: string): string | null => pageOn('hardcover.app', url);

/** The same for anilist.co (ADR 0029). */
export const anilistUrl = (url: string): string | null => pageOn('anilist.co', url);

/** What tells two suggested books apart; a server from before ADR 0029 says no provider. */
export function externalKey(book: { id: number; provider?: string }): string {
	return `${book.provider ?? 'hardcover'}:${book.id}`;
}

/** A cover the server serves itself (`/api/…`); pictures from elsewhere are never loaded. */
export function ownCover(url: string | null | undefined): string | null {
	return url && url.startsWith('/api/') ? url : null;
}
