// An ebook and its audiobook in step (ADR 0040): the conversions between a moment of the audio and
// a place in the text. The same rules as the server's `domain::in_step` and the app's
// `InStepMap`, held to the same table (fixtures/in-step.json).

export interface InStepMap {
	/** `[seconds on the whole audiobook, index into chapters, progression in that file]`. */
	anchors: number[][];
	/** The `href` of every file of the EPUB's spine. */
	chapters: string[];
	/** The words of a place, from a moment on. */
	titles: { seconds: number; title: string }[];
}

export interface Place {
	href: string;
	progression: number;
}

/** The least a place has to be away to be worth offering: about a page. */
const PAGE_S = 120;
/** Else: this share of the book, or a chapter, whichever is less. */
const SHARE = 0.02;

/** `href` as it is compared: no fragment, no leading slash, no percent-encoding. */
function plain(href: string): string {
	const path = href.split(/[#?]/)[0].replace(/^\/+/, '');
	try {
		return decodeURIComponent(path);
	} catch {
		return path;
	}
}

export function chapterOf(map: InStepMap, href: string): number | null {
	const wanted = plain(href);
	if (wanted === '') return null;
	const exact = map.chapters.findIndex((c) => plain(c) === wanted);
	if (exact >= 0) return exact;
	// A client that names it from the package's folder.
	const found = map.chapters
		.map((c, i) => (plain(c).endsWith(`/${wanted}`) ? i : -1))
		.filter((i) => i >= 0);
	return found.length === 1 ? found[0] : null;
}

/** Is the place of an anchor at or before this one? */
const behind = (a: number[], chapter: number, progression: number) =>
	a[1] < chapter || (a[1] === chapter && a[2] <= progression);

function lastWhere(anchors: number[][], test: (a: number[]) => boolean): number {
	let found = -1;
	for (let i = 0; i < anchors.length; i += 1) if (test(anchors[i])) found = i;
	return found;
}

/** The moment a place of the text is read at; null outside what is paired. */
export function secondsOf(map: InStepMap, href: string, progression: number): number | null {
	const chapter = chapterOf(map, href);
	if (chapter === null || map.anchors.length === 0) return null;
	const at = Math.min(1, Math.max(0, progression));
	const first = map.anchors[0];
	const last = map.anchors[map.anchors.length - 1];
	if (!behind(first, chapter, at) || chapter > last[1] || (chapter === last[1] && at > last[2])) {
		return null;
	}
	const i = lastWhere(map.anchors, (a) => behind(a, chapter, at));
	const a = map.anchors[i];
	const b = map.anchors[i + 1];
	if (b && a[1] === chapter && b[1] === chapter && b[2] > a[2]) {
		return a[0] + ((b[0] - a[0]) * (at - a[2])) / (b[2] - a[2]);
	}
	return a[0];
}

/** The place that is read at a moment of the audio; null outside what is paired. */
export function placeAt(map: InStepMap, seconds: number): Place | null {
	const n = map.anchors.length;
	if (n === 0 || seconds < map.anchors[0][0] || seconds > map.anchors[n - 1][0]) return null;
	const i = lastWhere(map.anchors, (a) => a[0] <= seconds);
	const a = map.anchors[i];
	const b = map.anchors[i + 1];
	let chapter = a[1];
	let progression = a[2];
	if (b && b[1] === a[1]) {
		const span = b[0] - a[0];
		if (span > 0) progression += ((b[2] - a[2]) * (seconds - a[0])) / span;
	} else if (b && seconds > a[0]) {
		// Between two files, and no moment of either: what is read next.
		chapter = b[1];
		progression = b[2];
	}
	const href = map.chapters[chapter];
	return href === undefined ? null : { href, progression };
}

/**
 * Is the place at `there` seconds worth offering to somebody who is at `here` seconds: more than a
 * page away, and more than 2% of the book or a chapter's length. A `here` outside the map counts
 * as its start or its end; a `there` outside it is never offered.
 */
export function worthOffering(map: InStepMap, here: number, there: number): boolean {
	const n = map.anchors.length;
	if (n === 0) return false;
	const first = map.anchors[0][0];
	const last = map.anchors[n - 1][0];
	if (there < first || there > last) return false;
	const at = Math.min(last, Math.max(first, here));
	let next = 0;
	while (next < map.titles.length && map.titles[next].seconds <= at) next += 1;
	const chapter =
		next === 0 ? Infinity : (map.titles[next]?.seconds ?? last) - map.titles[next - 1].seconds;
	return Math.abs(there - at) > Math.max(Math.min(SHARE * (last - first), chapter), PAGE_S);
}

/** As [`secondsOf`], with a place before the paired range at its start and one after at its end. */
export function secondsNear(map: InStepMap, href: string, progression: number): number {
	const found = secondsOf(map, href, progression);
	if (found !== null) return found;
	const chapter = chapterOf(map, href);
	const n = map.anchors.length;
	if (chapter !== null && chapter >= map.anchors[n - 1][1]) return map.anchors[n - 1][0];
	return map.anchors[0][0];
}

/** The words of the place read at `seconds`. */
export function titleAt(map: InStepMap, seconds: number): string {
	let title = '';
	for (const t of map.titles) {
		if (t.seconds > seconds) break;
		title = t.title;
	}
	return title;
}
