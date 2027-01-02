// When the other format of a book is worth offering (ADR 0040): it was used later, it is
// somewhere else, neither is finished, and it was not declined there already. Moving one place
// never writes the other.
import type { ProgressInfo } from '../api/progress';
import { FINISHED_PERCENT } from '../bookPage';
import { parseLocator } from '../reader/locator';
import {
	placeAt,
	secondsNear,
	secondsOf,
	titleAt,
	worthOffering,
	type InStepMap,
	type Place
} from './map';

export interface Offer {
	/** The other place, as a moment of the audio. */
	seconds: number;
	title: string;
}

export interface ReadingOffer extends Offer {
	place: Place;
}

const finished = (p: ProgressInfo | null) => p !== null && p.percent >= FINISHED_PERCENT;

const newer = (other: ProgressInfo, mine: ProgressInfo | null) =>
	mine === null || other.updated_at > mine.updated_at;

/** The place of a saved position of an ebook. */
export function placeOfProgress(progress: ProgressInfo | null): Place | null {
	const locator = parseLocator(progress?.locator);
	const progression = locator?.locations?.progression;
	return locator && progression !== undefined ? { href: locator.href, progression } : null;
}

/**
 * For the reader: where listening got to, when that is worth offering to somebody at `here` of
 * the ebook (null: at its start).
 */
export function readingOffer(
	map: InStepMap,
	here: Place | null,
	ebook: ProgressInfo | null,
	audio: ProgressInfo | null
): ReadingOffer | null {
	if (!audio || typeof audio.position_s !== 'number') return null;
	if (finished(ebook) || finished(audio) || !newer(audio, ebook)) return null;
	const there = audio.position_s;
	const place = placeAt(map, there);
	if (!place) return null;
	const from = here ? secondsNear(map, here.href, here.progression) : (map.anchors[0]?.[0] ?? 0);
	if (!worthOffering(map, from, there)) return null;
	return { seconds: there, title: titleAt(map, there), place };
}

/** For the player: where reading got to, when that is worth offering at `here` seconds. */
export function listeningOffer(
	map: InStepMap,
	here: number,
	ebook: ProgressInfo | null,
	audio: ProgressInfo | null
): Offer | null {
	const place = placeOfProgress(ebook);
	if (!ebook || !place) return null;
	if (finished(ebook) || finished(audio) || !newer(ebook, audio)) return null;
	const there = secondsOf(map, place.href, place.progression);
	if (there === null || !worthOffering(map, here, there)) return null;
	return { seconds: there, title: titleAt(map, there) };
}

// ---- declined ----

/** The other place has to move this far (seconds) to be offered again. */
const MOVED_S = 60;

const key = (itemId: number) => `moreader.inStep.declined.${itemId}`;

/** Remember that the offer made in `itemId` was turned down. */
export function decline(itemId: number, offer: Offer): void {
	try {
		localStorage.setItem(key(itemId), String(offer.seconds));
	} catch {
		// Private windows: asked again next time.
	}
}

export function declined(itemId: number, offer: Offer): boolean {
	try {
		const at = localStorage.getItem(key(itemId));
		return at !== null && Math.abs(Number(at) - offer.seconds) < MOVED_S;
	} catch {
		return false;
	}
}
