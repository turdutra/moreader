// What a card of the Continue row says and opens (ADR 0023, amendment of 2027-01-02). The server decides
// which cards there are; this is pure and tested, the component only draws it.
import type { ContinueEntry } from './api/progress';
import { formatClock } from './format';
import { t } from './i18n/index.svelte';
import { readerFor } from './reader/route';

/** What can be opened from a card: the book's place, or its other format's. */
export type Opens = Pick<ContinueEntry, 'item_id' | 'kind'>;

export const isAudio = (what: Opens) => readerFor(what.kind) === 'audio';

/** "Reading · 42%", "Listening · 42% · 1:02:05"; "Next" for the volume after the one that was finished. */
export function cardLine(entry: ContinueEntry): string {
	if (entry.next) return t('common.nextVolume');
	const what = isAudio(entry) ? t('web.continue.listening') : t('web.continue.reading');
	const at = isAudio(entry) && entry.position_s ? ` · ${formatClock(entry.position_s)}` : '';
	return `${what} · ${Math.round(entry.percent)}%${at}`;
}

/**
 * The reader's query for a card. The next volume is opened at its beginning, though there may be a place
 * in it of an earlier reading: one from before the volume before it was finished does not count. So the
 * address stays right when it is opened again later.
 */
export const readQuery = (entry: ContinueEntry): string =>
	entry.next ? `?since=${entry.updated_at}` : '';

/** The `since` of the reader's address: places up to this second do not count. */
export function sinceOf(value: string | null): number {
	const since = Number(value);
	return Number.isSafeInteger(since) && since > 0 ? since : 0;
}
